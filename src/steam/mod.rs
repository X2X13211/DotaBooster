use std::fs;
use std::path::{Path, PathBuf};

pub const CFG_FILENAME: &str = "gamestate_integration_dotabuster.cfg";

#[derive(Debug, Clone)]
pub struct DotaInstall {
    pub root: PathBuf,
    pub cfg_dir: PathBuf,
    pub cfg_file: PathBuf,
    pub has_executable: bool,
    pub cfg_installed: bool,
    pub cfg_matches_port: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LaunchOptionStatus {
    Configured,
    MissingFlag,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VideoMode {
    Borderless,
    Windowed,
    ExclusiveFullscreen,
    Unknown,
}

#[derive(Debug, Clone)]
pub struct SteamDiagnostics {
    #[allow(dead_code)]
    pub steam_path: Option<PathBuf>,
    pub installs: Vec<DotaInstall>,
    pub launch_option_status: LaunchOptionStatus,
    pub video_mode: VideoMode,
}

impl SteamDiagnostics {
    /// Returns the primary Dota 2 install (preferring the one that actually contains dota2.exe).
    pub fn primary_install(&self) -> Option<&DotaInstall> {
        self.installs
            .iter()
            .find(|i| i.has_executable)
            .or_else(|| self.installs.first())
    }

    pub fn is_cfg_ready(&self) -> bool {
        self.primary_install()
            .map(|i| i.cfg_installed && i.cfg_matches_port)
            .unwrap_or(false)
    }
}

pub fn build_gsi_cfg_content(port: u16, token: &str) -> String {
    format!(
        r#""DotaBooster Integration"
{{
    "uri"           "http://127.0.0.1:{port}/gsi"
    "timeout"       "5.0"
    "buffer"        "0.1"
    "throttle"      "0.2"
    "heartbeat"     "15.0"
    "auth"
    {{
        "token"     "{token}"
    }}
    "data"
    {{
        "provider"      "1"
        "map"           "1"
        "player"        "1"
        "hero"          "1"
        "abilities"     "1"
        "items"         "1"
        "buildings"     "1"
        "events"        "1"
        "draft"         "1"
        "minimap"       "1"
        "roshan"        "1"
        "couriers"      "1"
        "neutralitems"  "1"
        "wearables"     "0"
    }}
}}
"#
    )
}

/// Inspects Windows Registry, Steam libraryfolders.vdf, Dota 2 cfg folders, and launch options.
pub fn scan_steam_environment(port: u16) -> SteamDiagnostics {
    let steam_path = detect_steam_path();
    let mut library_roots = Vec::new();

    if let Some(ref sp) = steam_path {
        library_roots.push(sp.clone());
        let lib_vdf = sp.join("steamapps").join("libraryfolders.vdf");
        if let Ok(content) = fs::read_to_string(&lib_vdf) {
            for parsed_path in parse_library_paths_vdf(&content) {
                let p = PathBuf::from(parsed_path);
                if !library_roots.iter().any(|existing| same_path(existing, &p)) {
                    library_roots.push(p);
                }
            }
        }
    }

    let mut installs = Vec::new();
    let expected_uri = format!("127.0.0.1:{port}");

    for lib in library_roots {
        let dota_root = lib.join("steamapps").join("common").join("dota 2 beta");
        let cfg_dir = dota_root.join("game").join("dota").join("cfg");
        if !cfg_dir.exists() {
            continue;
        }
        let gsi_dir = cfg_dir.join("gamestate_integration");
        let cfg_file = gsi_dir.join(CFG_FILENAME);
        let exe_path = dota_root.join("game").join("bin").join("win64").join("dota2.exe");
        let has_executable = exe_path.exists();

        let (cfg_installed, cfg_matches_port) = match fs::read_to_string(&cfg_file) {
            Ok(txt) => (true, txt.contains(&expected_uri)),
            Err(_) => (false, false),
        };

        installs.push(DotaInstall {
            root: dota_root,
            cfg_dir: gsi_dir,
            cfg_file,
            has_executable,
            cfg_installed,
            cfg_matches_port,
        });
    }

    // Sort real installations with dota2.exe first.
    installs.sort_by_key(|i| !i.has_executable);

    let launch_option_status = steam_path
        .as_deref()
        .map(check_launch_options)
        .unwrap_or(LaunchOptionStatus::Unknown);

    let video_mode = detect_video_mode(&installs);

    SteamDiagnostics {
        steam_path,
        installs,
        launch_option_status,
        video_mode,
    }
}

/// Writes `gamestate_integration_dotabuster.cfg` into every detected Dota 2 install folder
/// (prefers the real install with `dota2.exe`, and also updates secondary cfg mirrors if present).
pub fn install_gsi_config(diag: &SteamDiagnostics, port: u16, token: &str) -> Result<PathBuf, String> {
    if diag.installs.is_empty() {
        return Err(
            "Папка Dota 2 не найдена автоматически. Укажите путь к game/dota/cfg вручную."
                .to_string(),
        );
    }
    let content = build_gsi_cfg_content(port, token);
    let mut primary_written = None;

    for install in &diag.installs {
        fs::create_dir_all(&install.cfg_dir)
            .map_err(|e| format!("Не удалось создать папку {}: {e}", install.cfg_dir.display()))?;
        fs::write(&install.cfg_file, &content)
            .map_err(|e| format!("Не удалось записать {}: {e}", install.cfg_file.display()))?;
        if primary_written.is_none() || install.has_executable {
            primary_written = Some(install.cfg_file.clone());
        }
    }

    primary_written.ok_or_else(|| "Не удалось определить путь установки".to_string())
}

#[allow(dead_code)]
pub fn install_gsi_config_at_dota_dir(
    selected_dir: &Path,
    port: u16,
    token: &str,
) -> Result<PathBuf, String> {
    let gsi_dir = resolve_gsi_dir(selected_dir).ok_or_else(|| {
        "В выбранной папке не найден каталог Dota 2 (ожидается dota 2 beta или game/dota/cfg)."
            .to_string()
    })?;
    fs::create_dir_all(&gsi_dir)
        .map_err(|e| format!("Не удалось создать папку {}: {e}", gsi_dir.display()))?;
    let cfg_file = gsi_dir.join(CFG_FILENAME);
    fs::write(&cfg_file, build_gsi_cfg_content(port, token))
        .map_err(|e| format!("Не удалось записать {}: {e}", cfg_file.display()))?;
    Ok(cfg_file)
}

#[allow(dead_code)]
fn resolve_gsi_dir(base: &Path) -> Option<PathBuf> {
    if base.ends_with("gamestate_integration") {
        return Some(base.to_path_buf());
    }
    if base.ends_with("cfg") {
        return Some(base.join("gamestate_integration"));
    }
    let direct = base.join("game").join("dota").join("cfg");
    if direct.exists() {
        return Some(direct.join("gamestate_integration"));
    }
    let dota_sub = base.join("dota").join("cfg");
    if dota_sub.exists() {
        return Some(dota_sub.join("gamestate_integration"));
    }
    None
}

#[cfg(windows)]
fn detect_steam_path() -> Option<PathBuf> {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;

    if let Ok(hkcu) = RegKey::predef(HKEY_CURRENT_USER).open_subkey("Software\\Valve\\Steam") {
        if let Ok(raw_path) = hkcu.get_value::<String, _>("SteamPath") {
            let p = PathBuf::from(raw_path.replace('/', "\\"));
            if p.exists() {
                return Some(p);
            }
        }
    }

    let fallback = PathBuf::from(r"C:\Program Files (x86)\Steam");
    fallback.exists().then_some(fallback)
}

#[cfg(not(windows))]
fn detect_steam_path() -> Option<PathBuf> {
    None
}

fn parse_library_paths_vdf(vdf: &str) -> Vec<String> {
    let mut paths = Vec::new();
    for line in vdf.lines() {
        let tokens: Vec<&str> = line
            .split('"')
            .enumerate()
            .filter_map(|(idx, part)| (idx % 2 == 1).then_some(part))
            .collect();
        if tokens.len() >= 2 && tokens[0].eq_ignore_ascii_case("path") {
            paths.push(tokens[1].replace("\\\\", "\\"));
        }
    }
    paths
}

fn check_launch_options(steam_path: &Path) -> LaunchOptionStatus {
    let userdata = steam_path.join("userdata");
    let Ok(entries) = fs::read_dir(userdata) else {
        return LaunchOptionStatus::Unknown;
    };

    let mut found_any_570 = false;
    for entry in entries.flatten() {
        let local_cfg = entry.path().join("config").join("localconfig.vdf");
        let Ok(txt) = fs::read_to_string(&local_cfg) else {
            continue;
        };
        if let Some(has_flag) = vdf_app_570_has_gsi_flag(&txt) {
            found_any_570 = true;
            if has_flag {
                return LaunchOptionStatus::Configured;
            }
        }
    }

    if found_any_570 {
        LaunchOptionStatus::MissingFlag
    } else {
        LaunchOptionStatus::Unknown
    }
}

/// Scans Steam's `localconfig.vdf` for app `"570"` and checks its `"LaunchOptions"` value.
fn vdf_app_570_has_gsi_flag(vdf: &str) -> Option<bool> {
    let lines: Vec<&str> = vdf.lines().collect();
    for (idx, line) in lines.iter().enumerate() {
        if line.trim() == "\"570\"" {
            let mut depth = 0i32;
            for sub in lines.iter().skip(idx + 1).take(120) {
                let t = sub.trim();
                if t == "{" {
                    depth += 1;
                } else if t == "}" {
                    depth -= 1;
                    if depth <= 0 {
                        break;
                    }
                } else if t.starts_with("\"LaunchOptions\"") {
                    return Some(t.to_ascii_lowercase().contains("-gamestateintegration"));
                }
            }
            return Some(false);
        }
    }
    None
}

fn same_path(a: &Path, b: &Path) -> bool {
    a.to_string_lossy()
        .eq_ignore_ascii_case(&b.to_string_lossy())
}

fn detect_video_mode(installs: &[DotaInstall]) -> VideoMode {
    for install in installs {
        let video_cfg = install.root.join("game").join("dota").join("cfg").join("video.txt");
        if let Ok(content) = fs::read_to_string(&video_cfg) {
            let mode = parse_video_mode(&content);
            if mode != VideoMode::Unknown {
                return mode;
            }
        }
    }
    VideoMode::Unknown
}

fn parse_video_mode(vdf: &str) -> VideoMode {
    let mut fullscreen: Option<bool> = None;
    let mut nowindowborder: Option<bool> = None;

    for line in vdf.lines() {
        let tokens: Vec<&str> = line
            .split('"')
            .enumerate()
            .filter_map(|(idx, part)| (idx % 2 == 1).then_some(part))
            .collect();
        if tokens.len() >= 2 {
            if tokens[0].eq_ignore_ascii_case("setting.fullscreen") {
                fullscreen = Some(tokens[1] == "1");
            } else if tokens[0].eq_ignore_ascii_case("setting.nowindowborder") {
                nowindowborder = Some(tokens[1] == "1");
            }
        }
    }

    match (fullscreen, nowindowborder) {
        (_, Some(true)) => VideoMode::Borderless,
        (Some(true), Some(false)) => VideoMode::ExclusiveFullscreen,
        (Some(false), Some(false)) => VideoMode::Windowed,
        _ => VideoMode::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_steam_library_folders() {
        let sample = r#"
"libraryfolders"
{
	"0"
	{
		"path"		"C:\\Program Files (x86)\\Steam"
	}
	"1"
	{
		"path"		"D:\\SteamLibrary"
	}
}
"#;
        let paths = parse_library_paths_vdf(sample);
        assert_eq!(paths, vec![r"C:\Program Files (x86)\Steam", r"D:\SteamLibrary"]);
    }

    #[test]
    fn detects_gamestateintegration_launch_option() {
        let vdf_ok = r#"
            "570"
            {
                "LastPlayed" "1700000000"
                "LaunchOptions" "-novid -gamestateintegration"
            }
        "#;
        assert_eq!(vdf_app_570_has_gsi_flag(vdf_ok), Some(true));

        let vdf_missing = r#"
            "570"
            {
                "LastPlayed" "1700000000"
                "LaunchOptions" "-novid"
            }
        "#;
        assert_eq!(vdf_app_570_has_gsi_flag(vdf_missing), Some(false));
    }

    #[test]
    fn detects_dota_video_borderless_vs_exclusive() {
        let borderless = r#"
            "setting.fullscreen"        "1"
            "setting.nowindowborder"    "1"
        "#;
        assert_eq!(parse_video_mode(borderless), VideoMode::Borderless);

        let exclusive = r#"
            "setting.fullscreen"        "1"
            "setting.nowindowborder"    "0"
        "#;
        assert_eq!(parse_video_mode(exclusive), VideoMode::ExclusiveFullscreen);
    }
}
