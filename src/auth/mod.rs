use image::GenericImageView;
use serde::{Deserialize, Serialize};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::time::{SystemTime, UNIX_EPOCH};

pub const DEFAULT_AUTH_URL: &str = "https://dotabooster.online";
pub const TELEGRAM_URL: &str = "https://t.me/dota_booster";
pub const BUG_REPORT_CATEGORIES: [&str; 7] = [
    "Оверлей в игре",
    "Миникарта и вижен",
    "Подбор и драфт",
    "Сборки и предметы",
    "Озвучка и таймеры",
    "Вход и подписка",
    "Другое",
];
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

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReferralSummary {
    pub code: String,
    pub link: String,
    pub invited_count: u32,
    pub rewarded_days: u32,
}

pub fn is_valid_signed_ref_code(code: &str) -> bool {
    let trimmed = code.trim();
    if trimmed.len() < 24 || trimmed.len() > 64 {
        return false;
    }
    let Some((login, hash_part)) = trimmed.rsplit_once('-') else {
        return false;
    };
    let login_ok = (3..=24).contains(&login.len())
        && login
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'));
    let hash_ok = hash_part.len() == 20 && hash_part.bytes().all(|b| b.is_ascii_hexdigit());
    login_ok && hash_ok
}

fn extract_ref_code_from_url(link: &str) -> &str {
    let trimmed = link.trim();
    if let Some(idx) = trimmed.find("ref=") {
        let rest = &trimmed[idx + 4..];
        rest.split(['&', '#']).next().unwrap_or("").trim()
    } else {
        trimmed
    }
}

impl ReferralSummary {
    pub fn has_signed_code(&self) -> bool {
        if is_valid_signed_ref_code(&self.code) {
            return true;
        }
        let from_link = extract_ref_code_from_url(&self.link);
        is_valid_signed_ref_code(from_link)
    }

    pub fn resolved_link(&self) -> String {
        let base = auth_base_url();
        let clean_code = self.code.trim();
        let code_from_link = extract_ref_code_from_url(&self.link);
        let code = if is_valid_signed_ref_code(clean_code) {
            clean_code
        } else if is_valid_signed_ref_code(code_from_link) {
            code_from_link
        } else {
            return String::new();
        };
        let clean_link = self.link.trim();
        if !clean_link.is_empty() && clean_link.contains("tab=pricing") && is_valid_signed_ref_code(code_from_link) {
            return clean_link.to_string();
        }
        format!("{base}/?tab=pricing&ref={}", url_encode_component(code))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthSession {
    pub username: String,
    pub email: String,
    pub session_token: String,
    pub referral: ReferralSummary,
    pub subscription: SubscriptionInfo,
}

#[derive(Debug, Clone)]
pub struct SubscriptionSyncResult {
    pub subscription: SubscriptionInfo,
    pub referral: ReferralSummary,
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
    pub fallback_url: String,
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
    referral_code: &'a str,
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
    referral_code: String,
    #[serde(default)]
    referral_link: String,
    #[serde(default)]
    referrals_count: u32,
    #[serde(default)]
    referrals_rewarded: u32,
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
struct SiteLatestReleaseResponse {
    #[serde(default)]
    ok: bool,
    #[serde(default)]
    version: String,
    #[serde(default)]
    download_url: String,
    #[serde(default)]
    mirror_url: String,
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
    referral_code: String,
    #[serde(default)]
    referral_link: String,
    #[serde(default)]
    referrals_count: u32,
    #[serde(default)]
    referrals_rewarded: u32,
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
                    referral: ReferralSummary {
                        code: resp.referral_code.trim().to_string(),
                        link: resp.referral_link.trim().to_string(),
                        invited_count: resp.referrals_count,
                        rewarded_days: resp.referrals_rewarded,
                    },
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

    let char_len = password.chars().count();
    if !(6..=64).contains(&char_len) || password.len() > 72 {
        return Err("Пароль должен содержать от 6 до 64 символов".to_string());
    }
    if password != confirm_password {
        return Err("Пароли не совпадают".to_string());
    }

    Ok((clean_user.to_string(), clean_email.to_string()))
}

pub fn normalize_referral_input(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    trimmed.chars().take(96).collect()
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
    if password.len() > 72 {
        return Err("Пароль слишком длинный (макс. 72 байта)".to_string());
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
    referral_code: &str,
) -> Result<AuthSession, String> {
    let (clean_user, clean_email) =
        validate_registration_fields(username, email, password, confirm_password)?;
    let clean_ref = normalize_referral_input(referral_code);

    let parsed = parse_auth_url(base_url)?;
    let endpoint = format!("{}/api/register", parsed.base_path);
    let payload = serde_json::to_vec(&RegisterRequest {
        username: &clean_user,
        email: &clean_email,
        password,
        referral_code: &clean_ref,
    })
    .map_err(|_| "Не удалось подготовить запрос".to_string())?;

    let (status, body) = winhttp_request_json("POST", &parsed, &endpoint, Some(&payload))?;
    parse_auth_response(status, &body, &clean_user)
}

pub fn fetch_subscription_sync(
    base_url: &str,
    username: &str,
) -> Result<SubscriptionSyncResult, String> {
    let clean_user = username.trim();
    if clean_user.is_empty() {
        return Ok(SubscriptionSyncResult {
            subscription: SubscriptionInfo::default(),
            referral: ReferralSummary::default(),
        });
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
    Ok(SubscriptionSyncResult {
        subscription: SubscriptionInfo {
            tier: parsed_resp.tier,
            plan_name: parsed_resp.plan_name,
            active: parsed_resp.active,
            days_left: parsed_resp.days_left,
            expires_at: parsed_resp.expires_at,
            features: parsed_resp.features,
        },
        referral: ReferralSummary {
            code: parsed_resp.referral_code.trim().to_string(),
            link: parsed_resp.referral_link.trim().to_string(),
            invited_count: parsed_resp.referrals_count,
            rewarded_days: parsed_resp.referrals_rewarded,
        },
    })
}

#[allow(dead_code)]
pub fn fetch_subscription_status(base_url: &str, username: &str) -> Result<SubscriptionInfo, String> {
    fetch_subscription_sync(base_url, username).map(|r| r.subscription)
}

pub fn spawn_subscription_check(
    username: String,
    ctx: eframe::egui::Context,
) -> mpsc::Receiver<Result<SubscriptionSyncResult, String>> {
    let (tx, rx) = mpsc::channel();
    let url = auth_base_url();
    std::thread::spawn(move || {
        let res = fetch_subscription_sync(&url, &username);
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
    referral_code: String,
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
            &referral_code,
        );
        let _ = tx.send(res);
        ctx.request_repaint();
    });
    rx
}

#[derive(Serialize)]
struct ReferralGenerateRequest<'a> {
    token: &'a str,
    nonce: &'a str,
}

#[derive(Deserialize)]
struct ReferralGenerateResponse {
    #[serde(default)]
    ok: bool,
    #[serde(default)]
    referral_code: String,
    #[serde(default)]
    referral_link: String,
    #[serde(default)]
    referrals_count: u32,
    #[serde(default)]
    referrals_rewarded: u32,
    #[serde(default)]
    detail: String,
}

static NONCE_SEQ: AtomicU64 = AtomicU64::new(1);

pub fn generate_random_hex8() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9E37_79B9_7F4A_7C15);
    let seq = NONCE_SEQ.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id() as u64;
    let mut x = nanos ^ seq.wrapping_mul(0xBF58_476D_1CE4_E5B9) ^ (pid << 17);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^= x >> 31;
    format!("{:08x}", (x as u32) ^ ((x >> 32) as u32))
}

pub fn generate_referral_link(
    base_url: &str,
    session_token: &str,
    nonce: &str,
) -> Result<ReferralSummary, String> {
    let tok = session_token.trim();
    if tok.is_empty() {
        return Err("Войдите в аккаунт для создания реферальной ссылки".to_string());
    }
    let parsed = parse_auth_url(base_url)?;
    let endpoint = format!("{}/api/referral/generate", parsed.base_path);
    let payload = serde_json::to_vec(&ReferralGenerateRequest { token: tok, nonce })
        .map_err(|_| "Не удалось подготовить запрос".to_string())?;
    let (status, body) = winhttp_request_json("POST", &parsed, &endpoint, Some(&payload))?;
    let parsed_resp = serde_json::from_slice::<ReferralGenerateResponse>(&body).ok();
    if !(200..300).contains(&status) {
        if status == 404 {
            return Err("Генерация ссылки на сервере пока недоступна".to_string());
        }
        if status == 401 {
            return Err("Сессия истекла — войдите в аккаунт заново".to_string());
        }
        let msg = parsed_resp
            .map(|r| r.detail)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("Ошибка генерации ссылки (HTTP {status})"));
        return Err(msg);
    }
    let resp = parsed_resp.ok_or_else(|| "Некорректный ответ сервера".to_string())?;
    if !resp.ok {
        let msg = if resp.detail.trim().is_empty() {
            "Не удалось сгенерировать ссылку".to_string()
        } else {
            resp.detail
        };
        return Err(msg);
    }
    Ok(ReferralSummary {
        code: resp.referral_code.trim().to_string(),
        link: resp.referral_link.trim().to_string(),
        invited_count: resp.referrals_count,
        rewarded_days: resp.referrals_rewarded,
    })
}

pub fn spawn_generate_referral(
    session_token: String,
    ctx: eframe::egui::Context,
) -> mpsc::Receiver<Result<ReferralSummary, String>> {
    let (tx, rx) = mpsc::channel();
    let url = auth_base_url();
    let nonce = generate_random_hex8();
    std::thread::spawn(move || {
        let res = generate_referral_link(&url, &session_token, &nonce);
        let _ = tx.send(res);
        ctx.request_repaint();
    });
    rx
}

#[derive(Clone)]
pub struct PreparedBugScreenshot {
    pub name: String,
    pub data_url: String,
    pub thumb_rgba: Vec<u8>,
    pub thumb_w: u32,
    pub thumb_h: u32,
}

pub fn encode_base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as usize;
        let b1 = *chunk.get(1).unwrap_or(&0) as usize;
        let b2 = *chunk.get(2).unwrap_or(&0) as usize;
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[(triple >> 18) & 0x3F] as char);
        out.push(TABLE[(triple >> 12) & 0x3F] as char);
        out.push(if chunk.len() > 1 {
            TABLE[(triple >> 6) & 0x3F] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[triple & 0x3F] as char
        } else {
            '='
        });
    }
    out
}

pub fn prepare_bug_screenshot(path: &Path) -> Result<PreparedBugScreenshot, String> {
    let meta = std::fs::metadata(path)
        .map_err(|_| "Не удалось открыть выбранный скриншот".to_string())?;
    if meta.len() > 25 * 1024 * 1024 {
        return Err("Файл слишком большой (максимум 25 МБ)".to_string());
    }
    let raw = std::fs::read(path)
        .map_err(|_| "Не удалось прочитать файл скриншота".to_string())?;
    let img = image::load_from_memory(&raw)
        .map_err(|_| "Поддерживаются только изображения PNG, JPG и WEBP".to_string())?;
    encode_prepared_bug_image(
        path.file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("screenshot.png")
            .to_string(),
        img,
    )
}

fn encode_prepared_bug_image(
    name: String,
    img: image::DynamicImage,
) -> Result<PreparedBugScreenshot, String> {
    let (orig_w, orig_h) = img.dimensions();
    if orig_w == 0 || orig_h == 0 {
        return Err("Пустое изображение".to_string());
    }
    let base_img = if orig_w > 1280 || orig_h > 1280 {
        img.resize(1280, 1280, image::imageops::FilterType::Triangle)
    } else {
        img
    };

    let thumb_img = base_img.resize_to_fill(128, 80, image::imageops::FilterType::Triangle);
    let thumb_rgba8 = thumb_img.into_rgba8();
    let (thumb_w, thumb_h) = thumb_rgba8.dimensions();

    let mut chosen_jpeg: Option<Vec<u8>> = None;
    for scale in [1.0_f32, 0.8, 0.62] {
        let candidate = if (scale - 1.0).abs() < f32::EPSILON {
            base_img.to_rgb8()
        } else {
            let (bw, bh) = base_img.dimensions();
            let nw = ((bw as f32) * scale).round().max(1.0) as u32;
            let nh = ((bh as f32) * scale).round().max(1.0) as u32;
            base_img
                .resize(nw, nh, image::imageops::FilterType::Triangle)
                .to_rgb8()
        };
        let (cw, ch) = candidate.dimensions();
        for quality in [84_u8, 70, 56, 42] {
            let mut buf = Vec::new();
            let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(
                Cursor::new(&mut buf),
                quality,
            );
            enc.encode(
                candidate.as_raw(),
                cw,
                ch,
                image::ExtendedColorType::Rgb8,
            )
            .map_err(|_| "Не удалось сжать скриншот".to_string())?;
            if buf.len() <= 340 * 1024 {
                chosen_jpeg = Some(buf);
                break;
            }
        }
        if chosen_jpeg.is_some() {
            break;
        }
    }

    let jpeg_bytes =
        chosen_jpeg.ok_or_else(|| "Скриншот не поместился в лимит размера".to_string())?;
    let data_url = format!("data:image/jpeg;base64,{}", encode_base64(&jpeg_bytes));
    Ok(PreparedBugScreenshot {
        name,
        data_url,
        thumb_rgba: thumb_rgba8.into_raw(),
        thumb_w,
        thumb_h,
    })
}

pub fn spawn_prepare_bug_screenshot(
    path: PathBuf,
    ctx: eframe::egui::Context,
) -> mpsc::Receiver<Result<PreparedBugScreenshot, String>> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let res = prepare_bug_screenshot(&path);
        let _ = tx.send(res);
        ctx.request_repaint();
    });
    rx
}

#[cfg(windows)]
fn read_clipboard_dib_bytes() -> Option<Vec<u8>> {
    const CF_DIB: u32 = 8;
    #[link(name = "user32")]
    extern "system" {
        fn IsClipboardFormatAvailable(format: u32) -> i32;
        fn OpenClipboard(hwnd_new_owner: isize) -> i32;
        fn GetClipboardData(u_format: u32) -> isize;
        fn CloseClipboard() -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalSize(h_mem: isize) -> usize;
        fn GlobalLock(h_mem: isize) -> *const u8;
        fn GlobalUnlock(h_mem: isize) -> i32;
    }
    unsafe {
        if IsClipboardFormatAvailable(CF_DIB) == 0 || OpenClipboard(0) == 0 {
            return None;
        }
        let h_mem = GetClipboardData(CF_DIB);
        let mut out = None;
        if h_mem != 0 {
            let sz = GlobalSize(h_mem);
            let ptr = GlobalLock(h_mem);
            if !ptr.is_null() && sz >= 40 && sz <= 48 * 1024 * 1024 {
                out = Some(std::slice::from_raw_parts(ptr, sz).to_vec());
            }
            if !ptr.is_null() {
                GlobalUnlock(h_mem);
            }
        }
        CloseClipboard();
        out
    }
}

#[cfg(windows)]
fn decode_cf_dib_to_image(dib: &[u8]) -> Result<image::DynamicImage, String> {
    if dib.len() < 40 {
        return Err("В буфере обмена нет изображения".to_string());
    }
    let bi_size = u32::from_le_bytes(dib[0..4].try_into().unwrap()) as usize;
    let width_raw = i32::from_le_bytes(dib[4..8].try_into().unwrap());
    let height_raw = i32::from_le_bytes(dib[8..12].try_into().unwrap());
    let bpp = u16::from_le_bytes(dib[14..16].try_into().unwrap());
    let compression = u32::from_le_bytes(dib[16..20].try_into().unwrap());
    if bi_size < 40 || bi_size > dib.len() || width_raw <= 0 || height_raw == 0 {
        return Err("Неподдерживаемый формат изображения из буфера обмена".to_string());
    }
    let width = width_raw as u32;
    let height = height_raw.unsigned_abs();
    if width > 8192 || height > 8192 || !matches!(bpp, 24 | 32) || !matches!(compression, 0 | 3) {
        return Err("Поддерживается вставка скриншотов 24/32-bit из буфера обмена".to_string());
    }
    let top_down = height_raw < 0;
    let masks_extra = if bi_size == 40 && compression == 3 { 12 } else { 0 };
    let px_offset = bi_size.saturating_add(masks_extra);
    let stride = (((width as usize) * (bpp as usize / 8)) + 3) & !3;
    let needed = px_offset.saturating_add(stride.saturating_mul(height as usize));
    if needed > dib.len() {
        return Err("Повреждённые данные изображения в буфере обмена".to_string());
    }

    let px = &dib[px_offset..];
    let mut rgba = vec![0u8; (width as usize) * (height as usize) * 4];
    let mut any_nonzero_alpha = bpp == 24;
    for row in 0..height as usize {
        let src_row = if top_down { row } else { (height as usize) - 1 - row };
        let src_line = &px[src_row * stride..src_row * stride + (width as usize) * (bpp as usize / 8)];
        let dst_line = &mut rgba[row * (width as usize) * 4..(row + 1) * (width as usize) * 4];
        if bpp == 32 {
            for col in 0..width as usize {
                let b = src_line[col * 4];
                let g = src_line[col * 4 + 1];
                let r = src_line[col * 4 + 2];
                let a = src_line[col * 4 + 3];
                if a != 0 {
                    any_nonzero_alpha = true;
                }
                dst_line[col * 4] = r;
                dst_line[col * 4 + 1] = g;
                dst_line[col * 4 + 2] = b;
                dst_line[col * 4 + 3] = a;
            }
        } else {
            for col in 0..width as usize {
                let b = src_line[col * 3];
                let g = src_line[col * 3 + 1];
                let r = src_line[col * 3 + 2];
                dst_line[col * 4] = r;
                dst_line[col * 4 + 1] = g;
                dst_line[col * 4 + 2] = b;
                dst_line[col * 4 + 3] = 255;
            }
        }
    }
    if !any_nonzero_alpha {
        for chunk in rgba.chunks_exact_mut(4) {
            chunk[3] = 255;
        }
    }
    let img_buf = image::RgbaImage::from_raw(width, height, rgba)
        .ok_or_else(|| "Не удалось декодировать изображение из буфера".to_string())?;
    Ok(image::DynamicImage::ImageRgba8(img_buf))
}

#[cfg(windows)]
pub fn spawn_prepare_clipboard_bug_screenshot(
    ctx: eframe::egui::Context,
) -> Option<mpsc::Receiver<Result<PreparedBugScreenshot, String>>> {
    let dib = read_clipboard_dib_bytes()?;
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let res = decode_cf_dib_to_image(&dib)
            .and_then(|img| encode_prepared_bug_image("clipboard.png".to_string(), img));
        let _ = tx.send(res);
        ctx.request_repaint();
    });
    Some(rx)
}

#[cfg(not(windows))]
pub fn spawn_prepare_clipboard_bug_screenshot(
    _ctx: eframe::egui::Context,
) -> Option<mpsc::Receiver<Result<PreparedBugScreenshot, String>>> {
    None
}

#[derive(Serialize)]
struct SupportAlertRequest<'a> {
    username: &'a str,
    contact: &'a str,
    category: &'a str,
    title: &'a str,
    description: &'a str,
    screenshots: &'a [String],
    app_version: &'a str,
}

#[derive(Deserialize)]
struct SupportAlertResponse {
    #[serde(default)]
    ok: bool,
    #[serde(default)]
    id: u64,
    #[serde(default)]
    message: String,
    #[serde(default)]
    detail: String,
}

pub fn submit_support_alert(
    base_url: &str,
    username: &str,
    contact: &str,
    category: &str,
    title: &str,
    description: &str,
    screenshots: &[String],
) -> Result<String, String> {
    let clean_title = title.trim();
    let clean_desc = description.trim();
    if clean_title.chars().count() < 3 {
        return Err("Укажите заголовок проблемы (минимум 3 символа)".to_string());
    }
    if clean_desc.chars().count() < 5 {
        return Err("Опишите проблему подробнее (минимум 5 символов)".to_string());
    }
    let clean_cat = category.trim();
    if !BUG_REPORT_CATEGORIES.contains(&clean_cat) {
        return Err("Выберите раздел из списка".to_string());
    }

    let parsed = parse_auth_url(base_url)?;
    let endpoint = format!("{}/api/support/alerts", parsed.base_path);
    let payload = serde_json::to_vec(&SupportAlertRequest {
        username: username.trim(),
        contact: contact.trim(),
        category: clean_cat,
        title: clean_title,
        description: clean_desc,
        screenshots,
        app_version: APP_VERSION,
    })
    .map_err(|_| "Не удалось подготовить заявку".to_string())?;

    let (status, body) = winhttp_request_bytes(
        "POST",
        &parsed,
        &endpoint,
        Some(&payload),
        "Content-Type: application/json\r\nAccept: application/json\r\n\0",
        256 * 1024,
        15_000,
    )?;
    let parsed_resp = serde_json::from_slice::<SupportAlertResponse>(&body).ok();
    if !(200..300).contains(&status) {
        let msg = parsed_resp
            .map(|r| r.detail)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("Ошибка отправки в поддержку (HTTP {status})"));
        return Err(msg);
    }
    let resp = parsed_resp.ok_or_else(|| "Некорректный ответ сервера".to_string())?;
    if !resp.ok {
        return Err(if resp.detail.trim().is_empty() {
            "Не удалось отправить обращение".to_string()
        } else {
            resp.detail
        });
    }
    if !resp.message.trim().is_empty() {
        Ok(resp.message)
    } else if resp.id > 0 {
        Ok(format!("Обращение #{} отправлено в поддержку", resp.id))
    } else {
        Ok("Обращение отправлено в поддержку".to_string())
    }
}

pub fn spawn_submit_support_alert(
    username: String,
    contact: String,
    category: String,
    title: String,
    description: String,
    screenshots: Vec<String>,
    ctx: eframe::egui::Context,
) -> mpsc::Receiver<Result<String, String>> {
    let (tx, rx) = mpsc::channel();
    let url = auth_base_url();
    std::thread::spawn(move || {
        let res = submit_support_alert(
            &url,
            &username,
            &contact,
            &category,
            &title,
            &description,
            &screenshots,
        );
        let _ = tx.send(res);
        ctx.request_repaint();
    });
    rx
}

#[derive(Debug, Clone, Deserialize)]
pub struct SupportTicketItem {
    #[serde(default)]
    pub id: u64,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub status_label: String,
    #[serde(default)]
    pub screenshots_count: u32,
    #[serde(default)]
    pub created_at: u64,
}

#[derive(Deserialize)]
struct MySupportAlertsResponse {
    #[serde(default)]
    ok: bool,
    #[serde(default)]
    alerts: Vec<SupportTicketItem>,
    #[serde(default)]
    detail: String,
}

pub fn fetch_my_support_alerts(
    base_url: &str,
    session_token: &str,
) -> Result<Vec<SupportTicketItem>, String> {
    let tok = session_token.trim();
    if tok.is_empty() {
        return Err("Войдите в аккаунт заново для загрузки обращений".to_string());
    }
    let parsed = parse_auth_url(base_url)?;
    let endpoint = format!("{}/api/support/my-alerts", parsed.base_path);
    let payload = serde_json::to_vec(&SessionTokenRequest { token: tok })
        .map_err(|_| "Не удалось подготовить запрос".to_string())?;
    let (status, body) = winhttp_request_json("POST", &parsed, &endpoint, Some(&payload))?;
    let parsed_resp = serde_json::from_slice::<MySupportAlertsResponse>(&body).ok();
    if !(200..300).contains(&status) {
        if status == 404 {
            return Ok(Vec::new());
        }
        if status == 401 {
            return Err("Сессия истекла — войдите в аккаунт заново".to_string());
        }
        let msg = parsed_resp
            .map(|r| r.detail)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("Ошибка загрузки обращений (HTTP {status})"));
        return Err(msg);
    }
    let resp = parsed_resp.ok_or_else(|| "Некорректный ответ сервера".to_string())?;
    if !resp.ok {
        return Err(if resp.detail.trim().is_empty() {
            "Не удалось загрузить обращения".to_string()
        } else {
            resp.detail
        });
    }
    Ok(resp.alerts)
}

pub fn spawn_fetch_my_alerts(
    session_token: String,
    ctx: eframe::egui::Context,
) -> mpsc::Receiver<Result<Vec<SupportTicketItem>, String>> {
    let (tx, rx) = mpsc::channel();
    let url = auth_base_url();
    std::thread::spawn(move || {
        let res = fetch_my_support_alerts(&url, &session_token);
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

fn resolve_site_url(base_url: &str, url_or_path: &str) -> String {
    let trimmed = url_or_path.trim();
    if trimmed.starts_with("https://") || trimmed.starts_with("http://") {
        trimmed.to_string()
    } else if trimmed.starts_with('/') {
        format!("{}{}", base_url.trim_end_matches('/'), trimmed)
    } else if trimmed.is_empty() {
        String::new()
    } else {
        format!("{}/{}", base_url.trim_end_matches('/'), trimmed)
    }
}

fn fetch_latest_release_via_github(fallback_url: &str) -> Result<ReleaseUpdateInfo, String> {
    let parsed = parse_auth_url(GITHUB_RELEASES_API)?;
    let (status, body) = winhttp_request_bytes(
        "GET",
        &parsed,
        &parsed.base_path,
        None,
        "Accept: application/vnd.github+json\r\n\0",
        256 * 1024,
        7500,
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
    if version.is_empty() {
        return Err("Пустая версия релиза GitHub".to_string());
    }
    let is_newer = is_newer_version(&version, APP_VERSION);
    Ok(ReleaseUpdateInfo {
        version,
        download_url: exe_url,
        fallback_url: fallback_url.to_string(),
        is_newer,
    })
}

fn fetch_latest_release_via_site() -> Result<ReleaseUpdateInfo, String> {
    let base = auth_base_url();
    let parsed = parse_auth_url(&base)?;
    let path = resolve_site_url(&parsed.base_path, "/api/latest-release");
    let full_path = if parsed.base_path.is_empty() {
        "/api/latest-release".to_string()
    } else {
        path
    };
    let (status, body) = winhttp_request_bytes(
        "GET",
        &parsed,
        &full_path,
        None,
        "Accept: application/json\r\n\0",
        128 * 1024,
        8500,
    )?;
    if !(200..300).contains(&status) {
        return Err(format!("dotabooster.online HTTP {status}"));
    }
    let rel = serde_json::from_slice::<SiteLatestReleaseResponse>(&body)
        .map_err(|_| "Некорректный ответ dotabooster.online".to_string())?;
    let version = rel.version.trim().to_string();
    if !rel.ok || version.is_empty() || version.eq_ignore_ascii_case("local") {
        return Err("На сервере обновлений нет опубликованного релиза".to_string());
    }
    let mirror = resolve_site_url(
        &base,
        if rel.mirror_url.trim().is_empty() {
            "/download?proxy=1"
        } else {
            rel.mirror_url.trim()
        },
    );
    let primary = resolve_site_url(&base, &rel.download_url);
    let download_url = if primary.is_empty() {
        mirror.clone()
    } else {
        primary
    };
    let is_newer = is_newer_version(&version, APP_VERSION);
    Ok(ReleaseUpdateInfo {
        version,
        download_url,
        fallback_url: mirror,
        is_newer,
    })
}

pub fn fetch_latest_release_info() -> Result<ReleaseUpdateInfo, String> {
    let default_mirror = format!(
        "{}/download?proxy=1",
        auth_base_url().trim_end_matches('/')
    );
    match fetch_latest_release_via_github(&default_mirror) {
        Ok(info) => Ok(info),
        Err(gh_err) => fetch_latest_release_via_site().map_err(|site_err| {
            format!("{gh_err}; fallback: {site_err}")
        }),
    }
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

fn download_valid_exe_bytes(url: &str) -> Result<Vec<u8>, String> {
    let parsed = parse_auth_url(url)?;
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
        120_000,
    )?;
    if !(200..300).contains(&status) {
        return Err(format!("Не удалось скачать обновление (HTTP {status})"));
    }
    if bytes.len() < 500_000 || !bytes.starts_with(b"MZ") {
        return Err("Скачанный файл обновления повреждён".to_string());
    }
    Ok(bytes)
}

#[cfg(windows)]
pub fn spawn_install_release_update(
    download_url: String,
    fallback_url: String,
    ctx: eframe::egui::Context,
) -> mpsc::Receiver<Result<(), String>> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x08000000;

    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let res = (|| -> Result<(), String> {
            let bytes = match download_valid_exe_bytes(&download_url) {
                Ok(b) => b,
                Err(first_err) => {
                    let fb = fallback_url.trim();
                    if !fb.is_empty() && fb != download_url.trim() {
                        download_valid_exe_bytes(fb).map_err(|fb_err| {
                            format!("{first_err} (резервный канал dotabooster.online: {fb_err})")
                        })?
                    } else {
                        return Err(first_err);
                    }
                }
            };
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
    _fallback_url: String,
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

        WinHttpSetTimeouts(h_session, 6000, 8000, recv_timeout_ms, recv_timeout_ms);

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
            r#"{"ok":true,"username":"Invoker_9K","email":"inv@dota.gg","referral_code":"Invoker_9K-a1b2c3d4e5f60718293a","referral_link":"https://dotabooster.online/?tab=pricing&ref=Invoker_9K-a1b2c3d4e5f60718293a","referrals_count":2,"referrals_rewarded":20,"message":"Вход выполнен.","subscription":{"tier":"pro","plan_name":"DotaBooster Pro","active":true,"days_left":10,"expires_at":1900000000,"features":["Всё из тарифа Базовый"]}}"#.as_bytes(),
            "invoker_9k",
        )
        .unwrap();
        assert_eq!(ok.username, "Invoker_9K");
        assert_eq!(ok.email, "inv@dota.gg");
        assert!(ok.subscription.is_pro());
        assert_eq!(ok.subscription.days_left, 10);
        assert_eq!(ok.referral.code, "Invoker_9K-a1b2c3d4e5f60718293a");
        assert!(ok.referral.has_signed_code());
        assert_eq!(
            ok.referral.resolved_link(),
            "https://dotabooster.online/?tab=pricing&ref=Invoker_9K-a1b2c3d4e5f60718293a"
        );
        assert_eq!(ok.referral.invited_count, 2);
        assert_eq!(ok.referral.rewarded_days, 20);

        let url = subscriptions_url_for_user("crimson", "admin", "admin@dotabooster.local");
        assert!(url.contains("source=app"));
        assert!(url.contains("account=admin"));
        assert!(url.contains("email=admin%40dotabooster.local"));

        // Unsigned/legacy bare usernames must never resolve into forgeable referral links
        let unsigned = ReferralSummary {
            code: "admin".to_string(),
            link: "https://dotabooster.online/?ref=admin".to_string(),
            invited_count: 0,
            rewarded_days: 0,
        };
        assert!(!unsigned.has_signed_code());
        assert_eq!(unsigned.resolved_link(), "");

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
    fn encodes_base64_generates_nonce_and_compresses_bug_screenshot() {
        assert_eq!(encode_base64(b""), "");
        assert_eq!(encode_base64(b"Dota"), "RG90YQ==");
        let n1 = generate_random_hex8();
        let n2 = generate_random_hex8();
        assert_eq!(n1.len(), 8);
        assert!(n1.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_ne!(n1, n2);

        let big = image::DynamicImage::ImageRgba8(image::RgbaImage::from_fn(1920, 1080, |x, y| {
            image::Rgba([(x & 255) as u8, (y & 255) as u8, 120, 255])
        }));
        let prepared = encode_prepared_bug_image("shot.png".to_string(), big).unwrap();
        assert!(prepared.data_url.starts_with("data:image/jpeg;base64,"));
        assert!(prepared.data_url.len() <= 470_000);
        assert_eq!(prepared.thumb_w, 128);
        assert_eq!(prepared.thumb_h, 80);
        assert_eq!(prepared.thumb_rgba.len(), 128 * 80 * 4);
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
        // Over 72 UTF-8 bytes must be rejected before hitting bcrypt
        let cyrillic_40 = "ф".repeat(40);
        assert!(validate_registration_fields("valid_user", "a@b.com", &cyrillic_40, &cyrillic_40).is_err());
    }

    #[test]
    fn parses_site_fallback_release_and_resolves_urls() {
        let rel: SiteLatestReleaseResponse = serde_json::from_str(
            r#"{"ok":true,"version":"v0.3.6","download_url":"https://github.com/X2X13211/DotaBooster_Releases/releases/download/v0.3.6/DotaBooster.exe","mirror_url":"/download?proxy=1"}"#,
        )
        .unwrap();
        assert!(rel.ok);
        assert_eq!(
            resolve_site_url("https://dotabooster.online/", &rel.mirror_url),
            "https://dotabooster.online/download?proxy=1"
        );
        assert_eq!(
            resolve_site_url("https://dotabooster.online", &rel.download_url),
            "https://github.com/X2X13211/DotaBooster_Releases/releases/download/v0.3.6/DotaBooster.exe"
        );
    }
}
