use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::mpsc;

pub const DEFAULT_AUTH_URL: &str = "https://dotabooster.online";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const GITHUB_RELEASES_API: &str =
    "https://api.github.com/repos/X2X13211/DotaBooster_Releases/releases/latest";

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct SubscriptionInfo {
    #[serde(default = "default_sub_tier")]
    pub tier: String,
    #[serde(default = "default_sub_name")]
    pub plan_name: String,
    #[serde(default)]
    pub active: bool,
    #[serde(default)]
    pub days_left: u32,
    #[serde(default)]
    pub expires_at: u64,
    #[serde(default)]
    pub features: Vec<String>,
}

fn default_sub_tier() -> String {
    "basic".to_string()
}

fn default_sub_name() -> String {
    "Базовый".to_string()
}

pub fn default_basic_features() -> Vec<String> {
    vec![
        "Таймеры рун, Рошана и Аегиса".to_string(),
        "Базовая сборка предметов по стадиям".to_string(),
        "Озвучка: Аниме, Альтушка и Грязнулька".to_string(),
        "Пул «Мои герои» и 5 тем оформления".to_string(),
    ]
}

pub fn default_pro_features() -> Vec<String> {
    vec![
        "Всё из тарифа Базовый".to_string(),
        "Оверлей сборки над инвентарём и контр-слоты".to_string(),
        "Распознавание врагов на карте и трекер вардов".to_string(),
        "Доска тренера, прокачка скиллов, выкуп и вардинг".to_string(),
        "Живые тайминги, рамки, фоны и значки профиля".to_string(),
    ]
}

impl Default for SubscriptionInfo {
    fn default() -> Self {
        Self {
            tier: default_sub_tier(),
            plan_name: default_sub_name(),
            active: false,
            days_left: 0,
            expires_at: 0,
            features: default_basic_features(),
        }
    }
}

impl SubscriptionInfo {
    pub fn is_pro(&self) -> bool {
        self.active || self.tier.eq_ignore_ascii_case("pro")
    }

    pub fn effective_features(&self) -> Vec<String> {
        if !self.features.is_empty() {
            self.features.clone()
        } else if self.is_pro() {
            default_pro_features()
        } else {
            default_basic_features()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthSession {
    pub username: String,
    pub email: String,
    pub session_token: String,
    pub subscription: SubscriptionInfo,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedAuthSession {
    pub username: String,
    #[serde(default)]
    pub email: String,
    pub session_token: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseUpdateInfo {
    pub version: String,
    pub download_url: String,
    pub is_newer: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedAuthUrl {
    https: bool,
    host: String,
    port: u16,
    base_path: String,
}

#[derive(Serialize)]
struct LoginRequest<'a> {
    username: &'a str,
    password: &'a str,
}

#[derive(Serialize)]
struct SessionTokenRequest<'a> {
    token: &'a str,
}

#[derive(Serialize)]
struct RegisterRequest<'a> {
    username: &'a str,
    email: &'a str,
    password: &'a str,
}

#[derive(Deserialize)]
struct ApiAuthResponse {
    #[serde(default)]
    ok: bool,
    #[serde(default)]
    username: String,
    #[serde(default)]
    email: String,
    #[serde(default)]
    session_token: String,
    #[serde(default)]
    detail: String,
    #[serde(default)]
    message: String,
    #[serde(default)]
    subscription: Option<SubscriptionInfo>,
}

#[derive(Deserialize)]
struct GithubReleaseAsset {
    #[serde(default)]
    name: String,
    #[serde(default)]
    browser_download_url: String,
}

#[derive(Deserialize)]
struct GithubReleaseResponse {
    #[serde(default)]
    tag_name: String,
    #[serde(default)]
    assets: Vec<GithubReleaseAsset>,
}

#[derive(Deserialize)]
struct ApiSubscriptionResponse {
    #[serde(default)]
    ok: bool,
    #[serde(default = "default_sub_tier")]
    tier: String,
    #[serde(default = "default_sub_name")]
    plan_name: String,
    #[serde(default)]
    active: bool,
    #[serde(default)]
    days_left: u32,
    #[serde(default)]
    expires_at: u64,
    #[serde(default)]
    features: Vec<String>,
    #[serde(default)]
    detail: String,
}

pub fn auth_base_url() -> String {
    if let Ok(raw) = std::env::var("DOTABOOSTER_AUTH_URL") {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return trimmed.trim_end_matches('/').to_string();
        }
    }
    DEFAULT_AUTH_URL.to_string()
}

fn url_encode_component(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() * 2);
    for b in raw.as_bytes() {
        let ch = *b as char;
        if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.' | '~') {
            out.push(ch);
        } else {
            out.push('%');
            out.push_str(&format!("{b:02X}"));
        }
    }
    out
}

pub fn subscriptions_url_for_user(theme_slug: &str, username: &str, email: &str) -> String {
    let base = auth_base_url();
    let mut params = Vec::new();
    let slug = theme_slug.trim();
    if !slug.is_empty() {
        params.push(format!("theme={}", url_encode_component(slug)));
    }
    let clean_user = username.trim();
    if !clean_user.is_empty() {
        params.push("source=app".to_string());
        params.push(format!("account={}", url_encode_component(clean_user)));
        let clean_email = email.trim();
        if !clean_email.is_empty() {
            params.push(format!("email={}", url_encode_component(clean_email)));
        }
    }
    if params.is_empty() {
        format!("{base}/")
    } else {
        format!("{base}/?{}", params.join("&"))
    }
}

fn parse_auth_url(raw: &str) -> Result<ParsedAuthUrl, String> {
    let trimmed = raw.trim().trim_end_matches('/');
    let (https, rest) = if let Some(r) = trimmed.strip_prefix("https://") {
        (true, r)
    } else if let Some(r) = trimmed.strip_prefix("http://") {
        (false, r)
    } else {
        return Err("Некорректный URL сервера авторизации".to_string());
    };

    let (authority, path_part) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, ""),
    };

    let (host, port) = if let Some(colon) = authority.rfind(':') {
        let host_s = authority[..colon].trim();
        let port_s = authority[colon + 1..].trim();
        let port_n = port_s
            .parse::<u16>()
            .map_err(|_| "Некорректный порт сервера авторизации".to_string())?;
        (host_s.to_string(), port_n)
    } else {
        (authority.trim().to_string(), if https { 443 } else { 80 })
    };

    if host.is_empty() {
        return Err("Не указан хост сервера авторизации".to_string());
    }

    Ok(ParsedAuthUrl {
        https,
        host,
        port,
        base_path: path_part.trim_end_matches('/').to_string(),
    })
}

fn parse_auth_response(status: u32, body: &[u8], fallback_user: &str) -> Result<AuthSession, String> {
    let parsed = serde_json::from_slice::<ApiAuthResponse>(body).ok();
    if (200..300).contains(&status) {
        if let Some(resp) = parsed {
            if resp.ok {
                let uname = if resp.username.trim().is_empty() {
                    fallback_user.trim().to_string()
                } else {
                    resp.username.trim().to_string()
                };
                return Ok(AuthSession {
                    username: uname,
                    email: resp.email.trim().to_string(),
                    session_token: resp.session_token.trim().to_string(),
                    subscription: resp.subscription.unwrap_or_default(),
                });
            }
            if !resp.detail.trim().is_empty() {
                return Err(resp.detail);
            }
            if !resp.message.trim().is_empty() {
                return Err(resp.message);
            }
        }
        return Err("Некорректный ответ сервера авторизации".to_string());
    }

    if let Some(resp) = parsed {
        if !resp.detail.trim().is_empty() {
            return Err(resp.detail);
        }
        if !resp.message.trim().is_empty() {
            return Err(resp.message);
        }
    }

    if status == 401 {
        Err("Неверный логин или пароль".to_string())
    } else {
        Err(format!("Ошибка сервера (HTTP {status})"))
    }
}

pub fn validate_registration_fields(
    username: &str,
    email: &str,
    password: &str,
    confirm_password: &str,
) -> Result<(String, String), String> {
    let clean_user = username.trim();
    if clean_user.len() < 3
        || clean_user.len() > 24
        || !clean_user
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
    {
        return Err("Логин: 3–24 символа (латиница, цифры, _, ., -)".to_string());
    }

    let clean_email = email.trim();
    let valid_email = if let Some((local, domain)) = clean_email.split_once('@') {
        !local.is_empty()
            && !local.chars().any(char::is_whitespace)
            && !domain.contains('@')
            && domain.contains('.')
            && !domain.starts_with('.')
            && !domain.ends_with('.')
            && !domain.chars().any(char::is_whitespace)
            && clean_email.len() <= 120
    } else {
        false
    };
    if !valid_email {
        return Err("Укажите корректную почту".to_string());
    }

    if password.chars().count() < 6 || password.chars().count() > 64 {
        return Err("Пароль должен содержать от 6 до 64 символов".to_string());
    }
    if password != confirm_password {
        return Err("Пароли не совпадают".to_string());
    }

    Ok((clean_user.to_string(), clean_email.to_string()))
}

pub fn login_with_credentials(
    base_url: &str,
    username: &str,
    password: &str,
) -> Result<AuthSession, String> {
    let clean_user = username.trim();
    if clean_user.is_empty() {
        return Err("Введите логин".to_string());
    }
    if password.is_empty() {
        return Err("Введите пароль".to_string());
    }

    let parsed = parse_auth_url(base_url)?;
    let endpoint = format!("{}/api/login", parsed.base_path);
    let payload = serde_json::to_vec(&LoginRequest {
        username: clean_user,
        password,
    })
    .map_err(|_| "Не удалось подготовить запрос".to_string())?;

    let (status, body) = winhttp_request_json("POST", &parsed, &endpoint, Some(&payload))?;
    parse_auth_response(status, &body, clean_user)
}

fn auth_session_file_path() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .map(|p| p.join("DotaBuster").join("auth_session.json"))
}

pub fn load_saved_auth_session() -> Option<SavedAuthSession> {
    let path = auth_session_file_path()?;
    let raw = std::fs::read_to_string(path).ok()?;
    let parsed = serde_json::from_str::<SavedAuthSession>(&raw).ok()?;
    if parsed.session_token.trim().is_empty() || parsed.username.trim().is_empty() {
        return None;
    }
    Some(parsed)
}

pub fn save_saved_auth_session(session: &AuthSession) {
    let token = session.session_token.trim();
    if token.is_empty() || session.username.trim().is_empty() {
        return;
    }
    let Some(path) = auth_session_file_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let data = SavedAuthSession {
        username: session.username.clone(),
        email: session.email.clone(),
        session_token: token.to_string(),
    };
    if let Ok(json) = serde_json::to_string(&data) {
        let _ = std::fs::write(path, json);
    }
}

pub fn clear_saved_auth_session() {
    if let Some(path) = auth_session_file_path() {
        let _ = std::fs::remove_file(path);
    }
}

pub fn resume_saved_session(base_url: &str, token: &str) -> Result<AuthSession, String> {
    let clean_tok = token.trim();
    if clean_tok.is_empty() {
        return Err("SESSION_EXPIRED".to_string());
    }
    let parsed = parse_auth_url(base_url)?;
    let endpoint = format!("{}/api/session", parsed.base_path);
    let payload = serde_json::to_vec(&SessionTokenRequest { token: clean_tok })
        .map_err(|_| "Не удалось подготовить запрос".to_string())?;
    let (status, body) = winhttp_request_json("POST", &parsed, &endpoint, Some(&payload))?;
    if status == 401 || status == 403 || status == 404 {
        return Err("SESSION_EXPIRED".to_string());
    }
    parse_auth_response(status, &body, "")
}

pub fn spawn_session_resume(
    token: String,
    ctx: eframe::egui::Context,
) -> mpsc::Receiver<Result<AuthSession, String>> {
    let (tx, rx) = mpsc::channel();
    let url = auth_base_url();
    std::thread::spawn(move || {
        let res = resume_saved_session(&url, &token);
        let _ = tx.send(res);
        ctx.request_repaint();
    });
    rx
}

pub fn logout_with_token(token: String) {
    let clean = token.trim().to_string();
    if clean.is_empty() {
        return;
    }
    let url = auth_base_url();
    std::thread::spawn(move || {
        if let Ok(parsed) = parse_auth_url(&url) {
            let endpoint = format!("{}/api/logout", parsed.base_path);
            if let Ok(payload) = serde_json::to_vec(&SessionTokenRequest { token: &clean }) {
                let _ = winhttp_request_json("POST", &parsed, &endpoint, Some(&payload));
            }
        }
    });
}

pub fn register_with_credentials(
    base_url: &str,
    username: &str,
    email: &str,
    password: &str,
    confirm_password: &str,
) -> Result<AuthSession, String> {
    let (clean_user, clean_email) =
        validate_registration_fields(username, email, password, confirm_password)?;

    let parsed = parse_auth_url(base_url)?;
    let endpoint = format!("{}/api/register", parsed.base_path);
    let payload = serde_json::to_vec(&RegisterRequest {
        username: &clean_user,
        email: &clean_email,
        password,
    })
    .map_err(|_| "Не удалось подготовить запрос".to_string())?;

    let (status, body) = winhttp_request_json("POST", &parsed, &endpoint, Some(&payload))?;
    parse_auth_response(status, &body, &clean_user)
}

pub fn fetch_subscription_status(base_url: &str, username: &str) -> Result<SubscriptionInfo, String> {
    let clean_user = username.trim();
    if clean_user.is_empty() {
        return Ok(SubscriptionInfo::default());
    }
    let parsed = parse_auth_url(base_url)?;
    let endpoint = format!(
        "{}/api/subscription?username={}",
        parsed.base_path,
        url_encode_component(clean_user)
    );
    let (status, body) = winhttp_request_json("GET", &parsed, &endpoint, None)?;
    if !(200..300).contains(&status) {
        let msg = serde_json::from_slice::<ApiSubscriptionResponse>(&body)
            .map(|r| r.detail)
            .unwrap_or_default();
        return Err(if msg.trim().is_empty() {
            format!("Ошибка проверки подписки (HTTP {status})")
        } else {
            msg
        });
    }
    let parsed_resp: ApiSubscriptionResponse = serde_json::from_slice(&body)
        .map_err(|_| "Некорректный ответ проверки подписки".to_string())?;
    if !parsed_resp.ok && !parsed_resp.detail.trim().is_empty() {
        return Err(parsed_resp.detail);
    }
    Ok(SubscriptionInfo {
        tier: parsed_resp.tier,
        plan_name: parsed_resp.plan_name,
        active: parsed_resp.active,
        days_left: parsed_resp.days_left,
        expires_at: parsed_resp.expires_at,
        features: parsed_resp.features,
    })
}

pub fn spawn_subscription_check(
    username: String,
    ctx: eframe::egui::Context,
) -> mpsc::Receiver<Result<SubscriptionInfo, String>> {
    let (tx, rx) = mpsc::channel();
    let url = auth_base_url();
    std::thread::spawn(move || {
        let res = fetch_subscription_status(&url, &username);
        let _ = tx.send(res);
        ctx.request_repaint();
    });
    rx
}

pub fn spawn_login_request(
    username: String,
    password: String,
    ctx: eframe::egui::Context,
) -> mpsc::Receiver<Result<AuthSession, String>> {
    let (tx, rx) = mpsc::channel();
    let url = auth_base_url();
    std::thread::spawn(move || {
        let res = login_with_credentials(&url, &username, &password);
        let _ = tx.send(res);
        ctx.request_repaint();
    });
    rx
}

pub fn spawn_register_request(
    username: String,
    email: String,
    password: String,
    confirm_password: String,
    ctx: eframe::egui::Context,
) -> mpsc::Receiver<Result<AuthSession, String>> {
    let (tx, rx) = mpsc::channel();
    let url = auth_base_url();
    std::thread::spawn(move || {
        let res = register_with_credentials(
            &url,
            &username,
            &email,
            &password,
            &confirm_password,
        );
        let _ = tx.send(res);
        ctx.request_repaint();
    });
    rx
}

#[cfg(windows)]
pub fn open_url_in_browser(url: &str) -> bool {
    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(
            hwnd: isize,
            lpOperation: *const u16,
            lpFile: *const u16,
            lpParameters: *const u16,
            lpDirectory: *const u16,
            nShowCmd: i32,
        ) -> isize;
    }

    let op: Vec<u16> = "open\0".encode_utf16().collect();
    let target: Vec<u16> = format!("{url}\0").encode_utf16().collect();
    let res = unsafe {
        ShellExecuteW(
            0,
            op.as_ptr(),
            target.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            5, // SW_SHOW
        )
    };
    res > 32
}

#[cfg(not(windows))]
pub fn open_url_in_browser(_url: &str) -> bool {
    false
}

pub fn parse_semver_tuple(raw: &str) -> Option<(u32, u32, u32)> {
    let clean = raw.trim().trim_start_matches(['v', 'V']);
    if clean.is_empty() {
        return None;
    }
    let mut parts = clean.split('.');
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u32>().ok()?;
    let patch_part = parts
        .next()
        .unwrap_or("0")
        .split(['-', '+'])
        .next()
        .unwrap_or("0");
    let patch = patch_part.parse::<u32>().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer_version(remote: &str, current: &str) -> bool {
    match (parse_semver_tuple(remote), parse_semver_tuple(current)) {
        (Some(r), Some(c)) => r > c,
        _ => false,
    }
}

pub fn fetch_latest_release_info() -> Result<ReleaseUpdateInfo, String> {
    let parsed = parse_auth_url(GITHUB_RELEASES_API)?;
    let (status, body) = winhttp_request_bytes(
        "GET",
        &parsed,
        &parsed.base_path,
        None,
        "Accept: application/vnd.github+json\r\n\0",
        256 * 1024,
        6000,
    )?;
    if !(200..300).contains(&status) {
        return Err(format!("GitHub HTTP {status}"));
    }
    let rel = serde_json::from_slice::<GithubReleaseResponse>(&body)
        .map_err(|_| "Некорректный ответ GitHub Releases".to_string())?;
    let exe_url = rel
        .assets
        .into_iter()
        .find(|a| a.name.to_ascii_lowercase().ends_with(".exe") && !a.browser_download_url.is_empty())
        .map(|a| a.browser_download_url)
        .unwrap_or_else(|| {
            "https://github.com/X2X13211/DotaBooster_Releases/releases/latest/download/DotaBooster.exe".to_string()
        });
    let version = rel.tag_name.trim().to_string();
    let is_newer = is_newer_version(&version, APP_VERSION);
    Ok(ReleaseUpdateInfo {
        version,
        download_url: exe_url,
        is_newer,
    })
}

pub fn spawn_release_check(
    ctx: eframe::egui::Context,
) -> mpsc::Receiver<Result<ReleaseUpdateInfo, String>> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let res = fetch_latest_release_info();
        let _ = tx.send(res);
        ctx.request_repaint();
    });
    rx
}

#[cfg(windows)]
pub fn spawn_install_release_update(
    download_url: String,
    ctx: eframe::egui::Context,
) -> mpsc::Receiver<Result<(), String>> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x08000000;

    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let res = (|| -> Result<(), String> {
            let parsed = parse_auth_url(&download_url)?;
            let path = if parsed.base_path.is_empty() {
                "/"
            } else {
                parsed.base_path.as_str()
            };
            let (status, bytes) = winhttp_request_bytes(
                "GET",
                &parsed,
                path,
                None,
                "Accept: application/octet-stream, */*\r\n\0",
                80 * 1024 * 1024,
                60_000,
            )?;
            if !(200..300).contains(&status) {
                return Err(format!("Не удалось скачать обновление (HTTP {status})"));
            }
            if bytes.len() < 500_000 || !bytes.starts_with(b"MZ") {
                return Err("Скачанный файл обновления повреждён".to_string());
            }
            let current_exe =
                std::env::current_exe().map_err(|_| "Не определён путь приложения".to_string())?;
            let dir = current_exe
                .parent()
                .ok_or_else(|| "Не определена папка приложения".to_string())?;
            let staged_exe = dir.join("DotaBooster_update.exe");
            std::fs::write(&staged_exe, &bytes)
                .map_err(|e| format!("Не удалось записать обновление: {e}"))?;

            let bat_path = dir.join("_db_update.cmd");
            let bat = format!(
                "@echo off\r\nping -n 2 127.0.0.1 >nul\r\n:retry\r\nmove /y \"{}\" \"{}\" >nul 2>&1\r\nif errorlevel 1 (\r\n  ping -n 2 127.0.0.1 >nul\r\n  goto retry\r\n)\r\nstart \"\" \"{}\"\r\ndel \"%~f0\"\r\n",
                staged_exe.display(),
                current_exe.display(),
                current_exe.display()
            );
            std::fs::write(&bat_path, bat)
                .map_err(|e| format!("Не удалось создать скрипт обновления: {e}"))?;

            std::process::Command::new("cmd.exe")
                .args(["/C", &bat_path.to_string_lossy()])
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()
                .map_err(|e| format!("Не удалось запустить установку обновления: {e}"))?;
            Ok(())
        })();
        let _ = tx.send(res);
        ctx.request_repaint();
    });
    rx
}

#[cfg(not(windows))]
pub fn spawn_install_release_update(
    _download_url: String,
    ctx: eframe::egui::Context,
) -> mpsc::Receiver<Result<(), String>> {
    let (tx, rx) = mpsc::channel();
    let _ = tx.send(Err("Обновление поддерживается только на Windows".to_string()));
    ctx.request_repaint();
    rx
}

#[cfg(windows)]
fn winhttp_request_json(
    method: &str,
    target: &ParsedAuthUrl,
    path: &str,
    body: Option<&[u8]>,
) -> Result<(u32, Vec<u8>), String> {
    let hdrs = if body.is_some() {
        "Content-Type: application/json\r\nAccept: application/json\r\n\0"
    } else {
        "Accept: application/json\r\n\0"
    };
    winhttp_request_bytes(method, target, path, body, hdrs, 256 * 1024, 5000)
}

#[cfg(windows)]
fn winhttp_request_bytes(
    method: &str,
    target: &ParsedAuthUrl,
    path: &str,
    body: Option<&[u8]>,
    extra_headers_nul: &str,
    max_bytes: usize,
    recv_timeout_ms: i32,
) -> Result<(u32, Vec<u8>), String> {
    use std::ptr::null_mut;
    use windows_sys::Win32::Foundation::GetLastError;
    use windows_sys::Win32::Networking::WinHttp::{
        WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest,
        WinHttpQueryDataAvailable, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse,
        WinHttpSendRequest, WinHttpSetTimeouts, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
        WINHTTP_FLAG_SECURE, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
    };

    let agent: Vec<u16> = format!("DotaBooster/{APP_VERSION}\0").encode_utf16().collect();
    let host: Vec<u16> = format!("{}\0", target.host).encode_utf16().collect();
    let verb: Vec<u16> = format!("{method}\0").encode_utf16().collect();
    let obj: Vec<u16> = format!("{path}\0").encode_utf16().collect();
    let headers: Vec<u16> = extra_headers_nul.encode_utf16().collect();
    let header_chars = (headers.len().saturating_sub(1)) as u32;
    let flags = if target.https { WINHTTP_FLAG_SECURE } else { 0 };
    let body_slice = body.unwrap_or(&[]);
    let body_ptr = if body_slice.is_empty() {
        null_mut()
    } else {
        body_slice.as_ptr() as *mut _
    };

    unsafe {
        let h_session = WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            std::ptr::null(),
            std::ptr::null(),
            0,
        );
        if h_session.is_null() {
            return Err("Сервер не отвечает".to_string());
        }

        WinHttpSetTimeouts(h_session, 2500, 3500, recv_timeout_ms, recv_timeout_ms);

        let h_connect = WinHttpConnect(h_session, host.as_ptr(), target.port, 0);
        if h_connect.is_null() {
            WinHttpCloseHandle(h_session);
            return Err("Сервер не отвечает".to_string());
        }

        let h_req = WinHttpOpenRequest(
            h_connect,
            verb.as_ptr(),
            obj.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            flags,
        );
        if h_req.is_null() {
            WinHttpCloseHandle(h_connect);
            WinHttpCloseHandle(h_session);
            return Err("Сервер не отвечает".to_string());
        }

        let sent = WinHttpSendRequest(
            h_req,
            headers.as_ptr(),
            header_chars,
            body_ptr,
            body_slice.len() as u32,
            body_slice.len() as u32,
            0,
        );
        let recv = if sent != 0 {
            WinHttpReceiveResponse(h_req, null_mut())
        } else {
            0
        };
        if recv == 0 {
            let _ = GetLastError();
            WinHttpCloseHandle(h_req);
            WinHttpCloseHandle(h_connect);
            WinHttpCloseHandle(h_session);
            return Err("Сервер не отвечает".to_string());
        }

        let mut status: u32 = 0;
        let mut status_len: u32 = std::mem::size_of::<u32>() as u32;
        WinHttpQueryHeaders(
            h_req,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            std::ptr::null(),
            &mut status as *mut u32 as *mut _,
            &mut status_len,
            std::ptr::null_mut(),
        );

        let mut out: Vec<u8> = Vec::with_capacity(4096);
        loop {
            let mut avail: u32 = 0;
            if WinHttpQueryDataAvailable(h_req, &mut avail) == 0 || avail == 0 {
                break;
            }
            let chunk = avail.min(64 * 1024) as usize;
            let mut buf = vec![0u8; chunk];
            let mut read: u32 = 0;
            if WinHttpReadData(h_req, buf.as_mut_ptr() as *mut _, chunk as u32, &mut read) == 0
                || read == 0
            {
                break;
            }
            out.extend_from_slice(&buf[..read as usize]);
            if out.len() > max_bytes {
                break;
            }
        }

        WinHttpCloseHandle(h_req);
        WinHttpCloseHandle(h_connect);
        WinHttpCloseHandle(h_session);

        Ok((status, out))
    }
}

#[cfg(not(windows))]
fn winhttp_request_json(
    _method: &str,
    _target: &ParsedAuthUrl,
    _path: &str,
    _body: Option<&[u8]>,
) -> Result<(u32, Vec<u8>), String> {
    Err("Unsupported platform".to_string())
}

#[cfg(not(windows))]
fn winhttp_request_bytes(
    _method: &str,
    _target: &ParsedAuthUrl,
    _path: &str,
    _body: Option<&[u8]>,
    _extra_headers_nul: &str,
    _max_bytes: usize,
    _recv_timeout_ms: i32,
) -> Result<(u32, Vec<u8>), String> {
    Err("Unsupported platform".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_http_and_https_auth_urls() {
        let local = parse_auth_url("http://127.0.0.1:8000/").unwrap();
        assert!(!local.https);
        assert_eq!(local.host, "127.0.0.1");
        assert_eq!(local.port, 8000);
        assert_eq!(local.base_path, "");

        let remote = parse_auth_url("https://auth.dotabooster.local/api-gw/").unwrap();
        assert!(remote.https);
        assert_eq!(remote.host, "auth.dotabooster.local");
        assert_eq!(remote.port, 443);
        assert_eq!(remote.base_path, "/api-gw");
    }

    #[test]
    fn parses_login_and_register_responses() {
        let ok = parse_auth_response(
            200,
            r#"{"ok":true,"username":"Invoker_9K","email":"inv@dota.gg","message":"Вход выполнен.","subscription":{"tier":"pro","plan_name":"DotaBooster Pro","active":true,"days_left":30,"expires_at":1900000000,"features":["Всё из тарифа Базовый"]}}"#.as_bytes(),
            "invoker_9k",
        )
        .unwrap();
        assert_eq!(ok.username, "Invoker_9K");
        assert_eq!(ok.email, "inv@dota.gg");
        assert!(ok.subscription.is_pro());
        assert_eq!(ok.subscription.days_left, 30);

        let url = subscriptions_url_for_user("crimson", "admin", "admin@dotabooster.local");
        assert!(url.contains("source=app"));
        assert!(url.contains("account=admin"));
        assert!(url.contains("email=admin%40dotabooster.local"));

        let created = parse_auth_response(
            201,
            r#"{"ok":true,"username":"pudge_mid","message":"Аккаунт создан."}"#.as_bytes(),
            "pudge_mid",
        )
        .unwrap();
        assert_eq!(created.username, "pudge_mid");
        assert!(!created.subscription.is_pro());
        assert_eq!(created.subscription.effective_features().len(), 4);

        let err = parse_auth_response(
            409,
            r#"{"detail":"Эта почта уже зарегистрирована."}"#.as_bytes(),
            "pudge_mid",
        )
        .unwrap_err();
        assert_eq!(err, "Эта почта уже зарегистрирована.");
    }

    #[test]
    fn parses_semver_and_compares_versions() {
        assert_eq!(parse_semver_tuple("v0.3.1"), Some((0, 3, 1)));
        assert_eq!(parse_semver_tuple("0.4"), Some((0, 4, 0)));
        assert!(is_newer_version("v0.3.2", "0.3.1"));
        assert!(!is_newer_version("v0.3.1", "0.3.1"));
        assert!(!is_newer_version("v0.2.9", "0.3.1"));
    }

    #[test]
    fn rejects_invalid_login_and_registration_inputs() {
        assert!(login_with_credentials(DEFAULT_AUTH_URL, "   ", "pass123").is_err());
        assert!(login_with_credentials(DEFAULT_AUTH_URL, "user1", "").is_err());

        assert!(validate_registration_fields("ab", "a@b.com", "secret123", "secret123").is_err());
        assert!(validate_registration_fields("valid_user", "bad-email", "secret123", "secret123").is_err());
        assert!(validate_registration_fields("valid_user", "a@b.com", "12345", "12345").is_err());
        assert!(validate_registration_fields("valid_user", "a@b.com", "secret123", "other123").is_err());
        assert!(validate_registration_fields("valid_user", "a@b.com", "secret123", "secret123").is_ok());
    }
}
