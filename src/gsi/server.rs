use super::types::{GsiPayload, MatchPhase, NormalizedGameState};
use eframe::egui;
use std::io::Read;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tiny_http::{Response, Server};

static LAST_GSI_LOG_UNIX: AtomicU64 = AtomicU64::new(0);

fn logs_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("DotaBuster").join("logs")
}

fn maybe_dump_gsi_latest(raw_body: &str, normalized: &NormalizedGameState, now_unix: u64) {
    if cfg!(test) {
        return;
    }
    let min_interval = if normalized.is_in_match() { 2 } else { 15 };
    let prev = LAST_GSI_LOG_UNIX.load(Ordering::Relaxed);
    if now_unix.saturating_sub(prev) < min_interval {
        return;
    }
    LAST_GSI_LOG_UNIX.store(now_unix, Ordering::Relaxed);
    let dir = logs_dir();
    if std::fs::create_dir_all(&dir).is_ok() {
        let _ = std::fs::write(dir.join("gsi_latest.json"), raw_body);
    }
}

pub const DEFAULT_GSI_PORT: u16 = 47520;
pub const GSI_AUTH_TOKEN: &str = "dotabuster_local_v1";

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub enum ServerStatus {
    Starting,
    Listening(u16),
    BindError(String),
}

/// Shared state updated by the background HTTP listener and read by UI & coach threads.
pub struct SharedGsiState {
    pub status: Mutex<ServerStatus>,
    pub latest: Mutex<Option<NormalizedGameState>>,
    pub packet_count: Mutex<u64>,
    pub last_error: Mutex<Option<String>>,
    pub repaint_ctx: Mutex<Option<egui::Context>>,
    pub clock_anchor: Mutex<Option<(i32, Instant, bool)>>,
    pub shutdown: AtomicBool,
    pub packet_seq: AtomicU64,
    pub packet_notify: Condvar,
    pub notify_lock: Mutex<()>,
}

impl Default for SharedGsiState {
    fn default() -> Self {
        Self {
            status: Mutex::new(ServerStatus::Starting),
            latest: Mutex::new(None),
            packet_count: Mutex::new(0),
            last_error: Mutex::new(None),
            repaint_ctx: Mutex::new(None),
            clock_anchor: Mutex::new(None),
            shutdown: AtomicBool::new(false),
            packet_seq: AtomicU64::new(0),
            packet_notify: Condvar::new(),
            notify_lock: Mutex::new(()),
        }
    }
}

impl SharedGsiState {
    pub fn wait_for_packet_or_timeout(&self, timeout: std::time::Duration) {
        if let Ok(guard) = self.notify_lock.lock() {
            let _ = self.packet_notify.wait_timeout(guard, timeout);
        } else {
            std::thread::sleep(timeout);
        }
    }

    pub fn update_clock_anchor(&self, normalized: &NormalizedGameState) {
        let Ok(mut guard) = self.clock_anchor.lock() else {
            return;
        };
        let in_live = matches!(normalized.phase(), MatchPhase::PreGame | MatchPhase::InProgress);
        if !in_live {
            *guard = None;
            return;
        }
        let now = normalized.received_at.unwrap_or_else(Instant::now);
        let clk = normalized.map.clock_time;
        if normalized.map.paused {
            *guard = Some((clk, now, true));
            return;
        }
        match *guard {
            Some((prev_clk, prev_at, _)) if clk == prev_clk + 1 && now.duration_since(prev_at) <= Duration::from_millis(2400) => {
                // Caught exact integer second rollover from Dota 2 (~0.1s GSI throttle -> midpoint -45ms).
                let snapped = now.checked_sub(Duration::from_millis(45)).unwrap_or(now);
                *guard = Some((clk, snapped, true));
            }
            Some((prev_clk, _, _)) if (clk - prev_clk).abs() <= 1 => {}
            _ => {
                *guard = Some((clk, now, false));
            }
        }
    }

    pub fn synced_clock_now(&self, state: &mut NormalizedGameState) {
        if state.is_simulated
            || state.map.paused
            || !matches!(state.phase(), MatchPhase::PreGame | MatchPhase::InProgress)
        {
            return;
        }
        let now = Instant::now();
        let rec_age = state
            .received_at
            .map(|r| now.saturating_duration_since(r).as_secs_f32())
            .unwrap_or(0.0);
        if rec_age > 4.0 {
            return;
        }

        if let Ok(guard) = self.clock_anchor.lock() {
            if let Some((anchor_clk, anchor_at, locked)) = *guard {
                let raw_clk = state.map.clock_time;
                let synced = if locked {
                    let est = anchor_clk
                        + (now.saturating_duration_since(anchor_at).as_secs_f32() + 0.03)
                            .floor() as i32;
                    est.clamp(raw_clk, raw_clk + 1)
                } else {
                    let est = raw_clk + ((rec_age + 0.15).floor() as i32).clamp(0, 1);
                    est.max(raw_clk)
                };
                let delta = synced - raw_clk;
                if delta > 0 {
                    state.map.clock_time = synced;
                    state.map.game_time += delta;
                }
                return;
            }
        }
        let delta = ((rec_age + 0.15).floor() as i32).clamp(0, 1);
        if delta > 0 {
            state.map.clock_time += delta;
            state.map.game_time += delta;
        }
    }
}

/// Starts the local HTTP POST listener for Dota 2 Game State Integration.
pub fn spawn_gsi_server(port: u16, shared: Arc<SharedGsiState>) {
    std::thread::spawn(move || {
        let addr = format!("127.0.0.1:{port}");
        let server = match Server::http(&addr) {
            Ok(srv) => {
                if let Ok(mut s) = shared.status.lock() {
                    *s = ServerStatus::Listening(port);
                }
                srv
            }
            Err(err) => {
                if let Ok(mut s) = shared.status.lock() {
                    *s = ServerStatus::BindError(format!("Порт {port} занят: {err}"));
                }
                return;
            }
        };

        for mut request in server.incoming_requests() {
            if shared.shutdown.load(Ordering::Relaxed) {
                break;
            }

            // Cap single payload at 2 MiB to protect memory against malformed traffic.
            let mut body = String::new();
            let mut reader = request.as_reader().take(2 * 1024 * 1024);
            if let Err(err) = reader.read_to_string(&mut body) {
                let _ = request.respond(Response::empty(400));
                if let Ok(mut e) = shared.last_error.lock() {
                    *e = Some(format!("Ошибка чтения запроса: {err}"));
                }
                continue;
            }

            match serde_json::from_str::<GsiPayload>(&body) {
                Ok(raw) => {
                    // Reject requests with a foreign auth token if a token is explicitly supplied.
                    if let Some(token) = raw.auth.as_ref().and_then(|a| a.token.as_deref()) {
                        if token != GSI_AUTH_TOKEN {
                            let _ = request.respond(Response::empty(403));
                            continue;
                        }
                    }

                    let count = {
                        let mut c = shared.packet_count.lock().unwrap();
                        *c += 1;
                        *c
                    };
                    let now_unix = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .map(|d| d.as_secs())
                        .unwrap_or(0);

                    let normalized = NormalizedGameState::from_raw(&raw, count, now_unix);
                    let log_clone = normalized.clone();
                    shared.update_clock_anchor(&normalized);
                    if let Ok(mut latest) = shared.latest.lock() {
                        *latest = Some(normalized);
                    }
                    if let Ok(mut e) = shared.last_error.lock() {
                        *e = None;
                    }
                    shared.packet_seq.fetch_add(1, Ordering::Release);
                    shared.packet_notify.notify_all();

                    if let Ok(guard) = shared.repaint_ctx.lock() {
                        if let Some(ctx) = guard.as_ref() {
                            ctx.request_repaint();
                        }
                    }

                    // Reply 200 OK immediately before disk diagnostic logging so Dota 2's HTTP client never stalls.
                    let _ = request.respond(Response::empty(200));
                    maybe_dump_gsi_latest(&body, &log_clone, now_unix);
                }
                Err(err) => {
                    if let Ok(mut e) = shared.last_error.lock() {
                        *e = Some(format!("Некорректный JSON от клиента: {err}"));
                    }
                    let _ = request.respond(Response::empty(400));
                }
            }
        }
    });
}
