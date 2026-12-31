//! Fast, overlay-free capture of the Dota 2 window via Windows.Graphics.Capture (D3D11).
//! Keeps a persistent capture session + staging texture on the calling thread and falls back
//! gracefully to PrintWindow/BitBlt if WGC is unavailable or disabled by OS policy.

use super::CapturedRgba;
use std::cell::RefCell;
use std::ffi::c_void;
use std::time::{Duration, Instant};
use windows::core::Interface;
use windows::Graphics::Capture::{
    Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::SizeInt32;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_10_1,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Resource, ID3D11Texture2D,
    D3D11_BOX, D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAPPED_SUBRESOURCE,
    D3D11_MAP_READ, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::System::WinRT::Direct3D11::{
    CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};

struct WgcSessionState {
    hwnd_raw: isize,
    d3d_device: ID3D11Device,
    d3d_context: ID3D11DeviceContext,
    winrt_device: IDirect3DDevice,
    pool: Direct3D11CaptureFramePool,
    _session: GraphicsCaptureSession,
    pool_w: i32,
    pool_h: i32,
    staging: Option<(ID3D11Texture2D, u32, u32, DXGI_FORMAT)>,
    last_frame: Option<(CapturedRgba, Instant)>,
    last_roi: Option<((i32, i32, i32, i32), CapturedRgba, Instant)>,
    last_any_frame_at: Instant,
}

impl Drop for WgcSessionState {
    fn drop(&mut self) {
        self.staging = None;
        let _ = self._session.Close();
        let _ = self.pool.Close();
        unsafe {
            self.d3d_context.ClearState();
            self.d3d_context.Flush();
        }
    }
}

struct WgcManager {
    com_ready: bool,
    border_blocked: bool,
    cooldown_until: Option<Instant>,
    session: Option<WgcSessionState>,
}

thread_local! {
    static WGC_MANAGER: RefCell<WgcManager> = const {
        RefCell::new(WgcManager {
            com_ready: false,
            border_blocked: false,
            cooldown_until: None,
            session: None,
        })
    };
}

fn ensure_winrt_init(mgr: &mut WgcManager) {
    if mgr.com_ready {
        return;
    }
    // RPC_E_CHANGED_MODE (0x80010106) means apartment already initialized on this thread — still fine for WinRT.
    let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
    mgr.com_ready = true;
}

fn create_d3d11_device() -> windows::core::Result<(ID3D11Device, ID3D11DeviceContext, IDirect3DDevice)> {
    let levels = [D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_10_1];
    let mut device: Option<ID3D11Device> = None;
    let mut ctx: Option<ID3D11DeviceContext> = None;
    unsafe {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            None,
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            Some(&levels),
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut ctx),
        )?;
    }
    let d3d_device = device.ok_or_else(windows::core::Error::from_win32)?;
    let d3d_context = ctx.ok_or_else(windows::core::Error::from_win32)?;
    let dxgi_device: IDXGIDevice = d3d_device.cast()?;
    let insp = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi_device)? };
    let winrt_device: IDirect3DDevice = insp.cast()?;
    Ok((d3d_device, d3d_context, winrt_device))
}

fn init_session_for_window(hwnd_raw: isize, vp_w: i32, vp_h: i32) -> windows::core::Result<WgcSessionState> {
    if !GraphicsCaptureSession::IsSupported()? {
        return Err(windows::core::Error::from_win32());
    }
    let (d3d_device, d3d_context, winrt_device) = create_d3d11_device()?;
    let interop: IGraphicsCaptureItemInterop =
        windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
    let hwnd = HWND(hwnd_raw as *mut c_void);
    let item: GraphicsCaptureItem = unsafe { interop.CreateForWindow(hwnd)? };
    let item_sz = item.Size().unwrap_or(SizeInt32 {
        Width: vp_w.max(64),
        Height: vp_h.max(64),
    });
    let pool_w = item_sz.Width.max(64);
    let pool_h = item_sz.Height.max(64);
    let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
        &winrt_device,
        DirectXPixelFormat::B8G8R8A8UIntNormalized,
        2,
        SizeInt32 {
            Width: pool_w,
            Height: pool_h,
        },
    )?;
    let session = pool.CreateCaptureSession(&item)?;
    let _ = session.SetIsCursorCaptureEnabled(false);
    // Require borderless capture support (Win11 22000+): on Windows 10 SetIsBorderRequired(false)
    // fails, and starting WGC anyway draws a mandatory yellow capture border around Dota 2.
    let border_disabled = session.SetIsBorderRequired(false).is_ok()
        && !session.IsBorderRequired().unwrap_or(true);
    if !border_disabled {
        let _ = session.Close();
        let _ = pool.Close();
        return Err(windows::core::Error::new(
            windows::Win32::Foundation::E_ACCESSDENIED,
            "WGC yellow border cannot be disabled on this OS build",
        ));
    }
    session.StartCapture()?;

    Ok(WgcSessionState {
        hwnd_raw,
        d3d_device,
        d3d_context,
        winrt_device,
        pool,
        _session: session,
        pool_w,
        pool_h,
        staging: None,
        last_frame: None,
        last_roi: None,
        last_any_frame_at: Instant::now(),
    })
}

fn ensure_staging_texture(
    st: &mut WgcSessionState,
    w: u32,
    h: u32,
    fmt: DXGI_FORMAT,
) -> windows::core::Result<ID3D11Texture2D> {
    if let Some((ref tex, sw, sh, sfmt)) = st.staging {
        if sw == w && sh == h && sfmt == fmt {
            return Ok(tex.clone());
        }
    }
    let desc = D3D11_TEXTURE2D_DESC {
        Width: w,
        Height: h,
        MipLevels: 1,
        ArraySize: 1,
        Format: fmt,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_STAGING,
        BindFlags: 0,
        CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
        MiscFlags: 0,
    };
    let mut tex_opt: Option<ID3D11Texture2D> = None;
    unsafe {
        st.d3d_device.CreateTexture2D(&desc, None, Some(&mut tex_opt))?;
    }
    let tex = tex_opt.ok_or_else(windows::core::Error::from_win32)?;
    st.staging = Some((tex.clone(), w, h, fmt));
    Ok(tex)
}

fn readback_wgc_region(
    st: &mut WgcSessionState,
    frame: Direct3D11CaptureFrame,
    vp_w: i32,
    vp_h: i32,
    roi: Option<(i32, i32, i32, i32)>,
) -> windows::core::Result<CapturedRgba> {
    if let Ok(cs) = frame.ContentSize() {
        if cs.Width > 0 && cs.Height > 0 && (cs.Width != st.pool_w || cs.Height != st.pool_h) {
            st.pool_w = cs.Width;
            st.pool_h = cs.Height;
            let _ = st.pool.Recreate(
                &st.winrt_device,
                DirectXPixelFormat::B8G8R8A8UIntNormalized,
                2,
                cs,
            );
        }
    }

    let surface = frame.Surface()?;
    let access: IDirect3DDxgiInterfaceAccess = surface.cast()?;
    let src_tex: ID3D11Texture2D = unsafe { access.GetInterface()? };
    let mut desc = D3D11_TEXTURE2D_DESC::default();
    unsafe { src_tex.GetDesc(&mut desc) };
    if desc.Width < 64 || desc.Height < 64 {
        return Err(windows::core::Error::from_win32());
    }

    let tw = desc.Width as usize;
    let th = desc.Height as usize;
    let cw_client = (vp_w as usize).clamp(64, tw);
    let ch_client = (vp_h as usize).clamp(64, th);
    // Align cleanly onto client pixels if the capture comes from a windowed title-bar frame.
    let cx0 = tw.saturating_sub(cw_client) / 2;
    let cy0 = th.saturating_sub(ch_client).saturating_sub(cx0);

    let (rx, ry, copy_w, copy_h) = if let Some((x, y, w, h)) = roi {
        let rx = (x.max(0) as usize).min(cw_client.saturating_sub(16));
        let ry = (y.max(0) as usize).min(ch_client.saturating_sub(16));
        let rw = (w.max(16) as usize).min(cw_client.saturating_sub(rx));
        let rh = (h.max(16) as usize).min(ch_client.saturating_sub(ry));
        (rx, ry, rw, rh)
    } else {
        (0, 0, cw_client, ch_client)
    };

    let staging = ensure_staging_texture(st, desc.Width, desc.Height, desc.Format)?;
    let dst_res: ID3D11Resource = staging.cast()?;
    let src_res: ID3D11Resource = src_tex.cast()?;
    let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();

    unsafe {
        if roi.is_some() {
            let src_box = D3D11_BOX {
                left: (cx0 + rx) as u32,
                top: (cy0 + ry) as u32,
                front: 0,
                right: (cx0 + rx + copy_w) as u32,
                bottom: (cy0 + ry + copy_h) as u32,
                back: 1,
            };
            st.d3d_context
                .CopySubresourceRegion(&dst_res, 0, 0, 0, 0, &src_res, 0, Some(&src_box));
        } else {
            st.d3d_context.CopyResource(&dst_res, &src_res);
        }
        st.d3d_context
            .Map(&dst_res, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
    }

    let copy_result = (|| -> CapturedRgba {
        let map_x0 = if roi.is_some() { 0 } else { cx0 };
        let map_y0 = if roi.is_some() { 0 } else { cy0 };
        let pitch = mapped.RowPitch as usize;
        let mut rgba = vec![0u8; copy_w * copy_h * 4];

        for row in 0..copy_h {
            let src_row = unsafe {
                std::slice::from_raw_parts(
                    (mapped.pData as *const u8).add((map_y0 + row) * pitch + map_x0 * 4),
                    copy_w * 4,
                )
            };
            let dst_row = &mut rgba[row * copy_w * 4..(row + 1) * copy_w * 4];
            for px in 0..copy_w {
                let s = px * 4;
                dst_row[s] = src_row[s + 2];
                dst_row[s + 1] = src_row[s + 1];
                dst_row[s + 2] = src_row[s];
                dst_row[s + 3] = 255;
            }
        }
        CapturedRgba {
            w: copy_w,
            h: copy_h,
            rgba,
        }
    })();

    unsafe {
        st.d3d_context.Unmap(&dst_res, 0);
    }
    let _ = frame.Close();
    Ok(copy_result)
}

/// Captures Dota 2 client pixels cleanly via D3D11 Windows.Graphics.Capture (borderless, no overlays).
pub fn capture_dota_wgc(
    hwnd_raw: isize,
    vp_w: i32,
    vp_h: i32,
    non_black_check: fn(&[u8], usize, usize) -> bool,
) -> Option<CapturedRgba> {
    capture_dota_wgc_impl(hwnd_raw, vp_w, vp_h, None, non_black_check)
}

/// Captures only a sub-rectangle `(rx, ry, rw, rh)` of Dota 2's client area via GPU `CopySubresourceRegion`.
pub fn capture_dota_wgc_roi(
    hwnd_raw: isize,
    vp_w: i32,
    vp_h: i32,
    roi: (i32, i32, i32, i32),
    non_black_check: fn(&[u8], usize, usize) -> bool,
) -> Option<CapturedRgba> {
    capture_dota_wgc_impl(hwnd_raw, vp_w, vp_h, Some(roi), non_black_check)
}

/// True when an active WGC session recently produced valid Dota frames (< 2.5s),
/// letting callers skip synchronous multi-second PrintWindow stalls between DWM swaps.
pub fn is_session_healthy(hwnd_raw: isize) -> bool {
    WGC_MANAGER.with(|cell| {
        let mgr = cell.borrow();
        mgr.session
            .as_ref()
            .map(|s| s.hwnd_raw == hwnd_raw && s.last_any_frame_at.elapsed() <= Duration::from_millis(2500))
            .unwrap_or(false)
    })
}

/// Explicitly closes any active WGC capture session & D3D11 staging resources
/// (called on PostGame/Menu/alt-tab so DX11 swapchain teardown in Dota 2 is never held open).
pub fn release_session() {
    WGC_MANAGER.with(|cell| {
        let mut mgr = cell.borrow_mut();
        if mgr.session.take().is_some() {
            mgr.cooldown_until = Some(Instant::now() + Duration::from_millis(900));
        }
    });
}

fn capture_dota_wgc_impl(
    hwnd_raw: isize,
    vp_w: i32,
    vp_h: i32,
    roi: Option<(i32, i32, i32, i32)>,
    non_black_check: fn(&[u8], usize, usize) -> bool,
) -> Option<CapturedRgba> {
    if hwnd_raw == 0 || vp_w < 64 || vp_h < 64 {
        return None;
    }

    WGC_MANAGER.with(|cell| {
        let mut mgr = cell.borrow_mut();
        if mgr.border_blocked {
            return None;
        }
        let now = Instant::now();
        if mgr.cooldown_until.map(|t| now < t).unwrap_or(false) {
            return None;
        }
        ensure_winrt_init(&mut mgr);

        let need_new = mgr
            .session
            .as_ref()
            .map(|s| s.hwnd_raw != hwnd_raw)
            .unwrap_or(true);
        if need_new {
            mgr.session = None;
            match init_session_for_window(hwnd_raw, vp_w, vp_h) {
                Ok(sess) => {
                    mgr.session = Some(sess);
                    // Wait briefly once so the very first compositor frame arrives immediately.
                    std::thread::sleep(Duration::from_millis(24));
                }
                Err(err) => {
                    // Long cooldown / permanent block when WGC cannot run borderless (e.g. Windows 10),
                    // keeping PrintWindow/BitBlt active without yellow border.
                    if err.code() == windows::Win32::Foundation::E_ACCESSDENIED {
                        mgr.border_blocked = true;
                    }
                    mgr.cooldown_until = Some(now + Duration::from_secs(3600));
                    return None;
                }
            }
        }

        let st = mgr.session.as_mut()?;
        let mut latest_frame: Option<Direct3D11CaptureFrame> = None;
        for _ in 0..8 {
            match st.pool.TryGetNextFrame() {
                Ok(f) => {
                    if let Some(prev) = latest_frame.replace(f) {
                        let _ = prev.Close();
                    }
                }
                Err(_) => break,
            }
        }

        if let Some(frame) = latest_frame {
            match readback_wgc_region(st, frame, vp_w, vp_h, roi) {
                Ok(cap) if non_black_check(&cap.rgba, cap.w, cap.h) => {
                    let frame_now = Instant::now();
                    st.last_any_frame_at = frame_now;
                    if let Some(r) = roi {
                        st.last_roi = Some((r, cap.clone(), frame_now));
                    } else {
                        st.last_frame = Some((cap.clone(), frame_now));
                    }
                    return Some(cap);
                }
                Ok(_) => {}
                Err(_) => {
                    // Reset session cleanly and fall back to PrintWindow on transient DXGI failure.
                    mgr.session = None;
                    mgr.cooldown_until = Some(now + Duration::from_millis(500));
                    return None;
                }
            }
        }

        // Reuse fresh compositor frame up to 110ms for ROI / 180ms for full when DWM didn't emit a new swap between reads.
        if let Some(r) = roi {
            if let Some((ref full, ts)) = st.last_frame {
                if ts.elapsed() <= Duration::from_millis(180) {
                    if let Some(cropped) = full.crop(r.0, r.1, r.2, r.3) {
                        return Some(cropped);
                    }
                }
            }
            if let Some((cached_r, ref cached_roi, ts)) = st.last_roi {
                if cached_r == r && ts.elapsed() <= Duration::from_millis(110) {
                    return Some(cached_roi.clone());
                }
            }
        } else if let Some((ref cached, ts)) = st.last_frame {
            if ts.elapsed() <= Duration::from_millis(180)
                && (cached.w as i32 - vp_w).abs() <= 4
                && (cached.h as i32 - vp_h).abs() <= 4
            {
                return Some(cached.clone());
            }
        }

        // Only reset WGC if BOTH full and ROI reads produced zero frames for >3s (never reset just because
        // recent ticks were ROI-only while st.last_frame stayed untouched!).
        if st.last_any_frame_at.elapsed() > Duration::from_millis(3000) {
            mgr.session = None;
            mgr.cooldown_until = Some(now + Duration::from_millis(500));
        }
        None
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wgc_refuses_session_when_borderless_unavailable() {
        // Ensures capture_dota_wgc_roi cleanly sets borderless-denied cooldown without crashing
        // and leaves is_session_healthy(hwnd) false on Windows 10 (< Build 22000).
        let tray: Vec<u16> = "Shell_TrayWnd\0".encode_utf16().collect();
        let hwnd = unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::FindWindowW(
                tray.as_ptr(),
                std::ptr::null(),
            )
        };
        if !hwnd.is_null() {
            let res = capture_dota_wgc_roi(hwnd as isize, 1920, 48, (0, 0, 128, 48), |_, _, _| true);
            assert!(
                !GraphicsCaptureSession::IsSupported().unwrap_or(false)
                    || res.is_none()
                    || is_session_healthy(hwnd as isize),
                "unexpected inconsistent WGC session state"
            );
            if let Ok(ver) = std::process::Command::new("cmd").args(["/c", "ver"]).output() {
                let txt = String::from_utf8_lossy(&ver.stdout);
                if txt.contains("10.0.1") {
                    assert!(res.is_none(), "Windows 10 must reject WGC borderless session to avoid yellow border");
                    assert!(!is_session_healthy(hwnd as isize));
                }
            }
        }
    }
}
