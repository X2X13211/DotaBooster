use std::path::PathBuf;
use std::sync::mpsc::{self, Sender};

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum AudioMode {
    Chime,
    Voice,
    Muted,
}

impl AudioMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Chime => "Сигнал",
            Self::Voice => "Голос",
            Self::Muted => "Тихо",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Chime => Self::Voice,
            Self::Voice => Self::Muted,
            Self::Muted => Self::Chime,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoiceVerbosity {
    Quiet,
    Normal,
    Detailed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum VoiceNarrator {
    #[serde(alias = "Vasiliy")]
    Gryaznulka,
    #[serde(alias = "Irina")]
    Altushka,
    #[default]
    Anime,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct VoicePrefsCfg {
    #[serde(default)]
    pub narrator: VoiceNarrator,
    #[serde(default = "default_rate_pct")]
    pub rate_pct: i32,
    #[serde(default = "default_volume_pct")]
    pub volume_pct: i32,
    #[serde(default)]
    pub mode: Option<AudioMode>,
}

fn default_rate_pct() -> i32 {
    100
}

fn default_volume_pct() -> i32 {
    80
}

impl VoicePrefsCfg {
    pub fn resolved_mode(&self) -> AudioMode {
        self.mode.unwrap_or(AudioMode::Voice)
    }
}

impl Default for VoicePrefsCfg {
    fn default() -> Self {
        Self {
            narrator: VoiceNarrator::Anime,
            rate_pct: 100,
            volume_pct: 80,
            mode: Some(AudioMode::Voice),
        }
    }
}

fn voice_prefs_json_path() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .map(|p| p.join("DotaBuster").join("voice_config.json"))
}

pub fn load_voice_prefs() -> VoicePrefsCfg {
    let Some(path) = voice_prefs_json_path() else {
        return VoicePrefsCfg::default();
    };
    let Ok(raw) = std::fs::read_to_string(path) else {
        return VoicePrefsCfg::default();
    };
    serde_json::from_str::<VoicePrefsCfg>(&raw).unwrap_or_default()
}

pub fn save_voice_prefs(cfg: &VoicePrefsCfg) {
    let Some(path) = voice_prefs_json_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(cfg) {
        let _ = std::fs::write(path, json);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoiceClipKind {
    Greeting,
    SoundOn,
    RoleCarry,
    RoleMid,
    RoleOfflane,
    RoleSup4,
    RoleSup5,
    DraftStart,
    DraftPicked,
    StartGold,
    BountySoon,
    WaterSoon,
    WaterSoonNoBottle,
    WaterSpawn,
    WaterSpawnNoBottle,
    PowerSoon,
    PowerSpawn,
    LotusSoon,
    LotusSpawn,
    WisdomSoon,
    WisdomSpawn,
    TormentorSoon,
    TormentorSpawn,
    RoshanKilled,
    AegisExpiring,
    RoshanWindow,
    RoshanSpawned,
    RoshanControl,
    StackWindow,
    WardBuyObs,
    WardPlaceObs,
    WardBuySen,
    WardPlaceSen,
    HeroPressBkb,
    HeroLowHp,
    HeroNoTp,
    ItemAfford,
    ItemTip,
}

macro_rules! define_voice_pack {
    ($mod_name:ident, $folder:literal) => {
        mod $mod_name {
            use super::VoiceClipKind;

            pub static GREETING: &[u8] = include_bytes!(concat!("../../assets/voice/", $folder, "/greeting.wav"));
            pub static SOUND_ON: &[u8] = include_bytes!(concat!("../../assets/voice/", $folder, "/sound_on.wav"));
            pub static ROLE_CARRY: &[u8] = include_bytes!(concat!("../../assets/voice/", $folder, "/role_carry.wav"));
            pub static ROLE_MID: &[u8] = include_bytes!(concat!("../../assets/voice/", $folder, "/role_mid.wav"));
            pub static ROLE_OFFLANE: &[u8] = include_bytes!(concat!("../../assets/voice/", $folder, "/role_offlane.wav"));
            pub static ROLE_SUP4: &[u8] = include_bytes!(concat!("../../assets/voice/", $folder, "/role_sup4.wav"));
            pub static ROLE_SUP5: &[u8] = include_bytes!(concat!("../../assets/voice/", $folder, "/role_sup5.wav"));
            pub static DRAFT_START: &[u8] = include_bytes!(concat!("../../assets/voice/", $folder, "/draft_start.wav"));
            pub static DRAFT_PICKED: &[u8] = include_bytes!(concat!("../../assets/voice/", $folder, "/draft_picked.wav"));
            pub static START_GOLD: &[u8] = include_bytes!(concat!("../../assets/voice/", $folder, "/start_gold.wav"));
            pub static BOUNTY_SOON: &[u8] = include_bytes!(concat!("../../assets/voice/", $folder, "/bounty_soon.wav"));
            pub static WATER_SOON: &[u8] = include_bytes!(concat!("../../assets/voice/", $folder, "/water_soon.wav"));
            pub static WATER_SOON_NO_BOTTLE: &[u8] = include_bytes!(concat!("../../assets/voice/", $folder, "/water_soon_nobottle.wav"));
            pub static WATER_SPAWN: &[u8] = include_bytes!(concat!("../../assets/voice/", $folder, "/water_spawn.wav"));
            pub static WATER_SPAWN_NO_BOTTLE: &[u8] = include_bytes!(concat!("../../assets/voice/", $folder, "/water_spawn_nobottle.wav"));
            pub static POWER_SOON: &[u8] = include_bytes!(concat!("../../assets/voice/", $folder, "/power_soon.wav"));
            pub static POWER_SPAWN: &[u8] = include_bytes!(concat!("../../assets/voice/", $folder, "/power_spawn.wav"));
            pub static LOTUS_SOON: &[u8] = include_bytes!(concat!("../../assets/voice/", $folder, "/lotus_soon.wav"));
            pub static LOTUS_SPAWN: &[u8] = include_bytes!(concat!("../../assets/voice/", $folder, "/lotus_spawn.wav"));
            pub static WISDOM_SOON: &[u8] = include_bytes!(concat!("../../assets/voice/", $folder, "/wisdom_soon.wav"));
            pub static WISDOM_SPAWN: &[u8] = include_bytes!(concat!("../../assets/voice/", $folder, "/wisdom_spawn.wav"));
            pub static TORMENTOR_SOON: &[u8] = include_bytes!(concat!("../../assets/voice/", $folder, "/tormentor_soon.wav"));
            pub static TORMENTOR_SPAWN: &[u8] = include_bytes!(concat!("../../assets/voice/", $folder, "/tormentor_spawn.wav"));
            pub static ROSHAN_KILLED: &[u8] = include_bytes!(concat!("../../assets/voice/", $folder, "/roshan_killed.wav"));
            pub static AEGIS_EXPIRING: &[u8] = include_bytes!(concat!("../../assets/voice/", $folder, "/aegis_expiring.wav"));
            pub static ROSHAN_WINDOW: &[u8] = include_bytes!(concat!("../../assets/voice/", $folder, "/roshan_window.wav"));
            pub static ROSHAN_SPAWNED: &[u8] = include_bytes!(concat!("../../assets/voice/", $folder, "/roshan_spawned.wav"));
            pub static ROSHAN_CONTROL: &[u8] = include_bytes!(concat!("../../assets/voice/", $folder, "/roshan_control.wav"));
            pub static STACK_WINDOW: &[u8] = include_bytes!(concat!("../../assets/voice/", $folder, "/stack_window.wav"));
            pub static WARD_BUY_OBS: &[u8] = include_bytes!(concat!("../../assets/voice/", $folder, "/ward_buy_obs.wav"));
            pub static WARD_PLACE_OBS: &[u8] = include_bytes!(concat!("../../assets/voice/", $folder, "/ward_place_obs.wav"));
            pub static WARD_BUY_SEN: &[u8] = include_bytes!(concat!("../../assets/voice/", $folder, "/ward_buy_sen.wav"));
            pub static WARD_PLACE_SEN: &[u8] = include_bytes!(concat!("../../assets/voice/", $folder, "/ward_place_sen.wav"));
            pub static HERO_PRESS_BKB: &[u8] = include_bytes!(concat!("../../assets/voice/", $folder, "/hero_press_bkb.wav"));
            pub static HERO_LOW_HP: &[u8] = include_bytes!(concat!("../../assets/voice/", $folder, "/hero_low_hp.wav"));
            pub static HERO_NO_TP: &[u8] = include_bytes!(concat!("../../assets/voice/", $folder, "/hero_no_tp.wav"));
            pub static ITEM_AFFORD: &[u8] = include_bytes!(concat!("../../assets/voice/", $folder, "/item_afford.wav"));
            pub static ITEM_TIP: &[u8] = include_bytes!(concat!("../../assets/voice/", $folder, "/item_tip.wav"));

            pub fn clip(kind: VoiceClipKind) -> &'static [u8] {
                match kind {
                    VoiceClipKind::Greeting => GREETING,
                    VoiceClipKind::SoundOn => SOUND_ON,
                    VoiceClipKind::RoleCarry => ROLE_CARRY,
                    VoiceClipKind::RoleMid => ROLE_MID,
                    VoiceClipKind::RoleOfflane => ROLE_OFFLANE,
                    VoiceClipKind::RoleSup4 => ROLE_SUP4,
                    VoiceClipKind::RoleSup5 => ROLE_SUP5,
                    VoiceClipKind::DraftStart => DRAFT_START,
                    VoiceClipKind::DraftPicked => DRAFT_PICKED,
                    VoiceClipKind::StartGold => START_GOLD,
                    VoiceClipKind::BountySoon => BOUNTY_SOON,
                    VoiceClipKind::WaterSoon => WATER_SOON,
                    VoiceClipKind::WaterSoonNoBottle => WATER_SOON_NO_BOTTLE,
                    VoiceClipKind::WaterSpawn => WATER_SPAWN,
                    VoiceClipKind::WaterSpawnNoBottle => WATER_SPAWN_NO_BOTTLE,
                    VoiceClipKind::PowerSoon => POWER_SOON,
                    VoiceClipKind::PowerSpawn => POWER_SPAWN,
                    VoiceClipKind::LotusSoon => LOTUS_SOON,
                    VoiceClipKind::LotusSpawn => LOTUS_SPAWN,
                    VoiceClipKind::WisdomSoon => WISDOM_SOON,
                    VoiceClipKind::WisdomSpawn => WISDOM_SPAWN,
                    VoiceClipKind::TormentorSoon => TORMENTOR_SOON,
                    VoiceClipKind::TormentorSpawn => TORMENTOR_SPAWN,
                    VoiceClipKind::RoshanKilled => ROSHAN_KILLED,
                    VoiceClipKind::AegisExpiring => AEGIS_EXPIRING,
                    VoiceClipKind::RoshanWindow => ROSHAN_WINDOW,
                    VoiceClipKind::RoshanSpawned => ROSHAN_SPAWNED,
                    VoiceClipKind::RoshanControl => ROSHAN_CONTROL,
                    VoiceClipKind::StackWindow => STACK_WINDOW,
                    VoiceClipKind::WardBuyObs => WARD_BUY_OBS,
                    VoiceClipKind::WardPlaceObs => WARD_PLACE_OBS,
                    VoiceClipKind::WardBuySen => WARD_BUY_SEN,
                    VoiceClipKind::WardPlaceSen => WARD_PLACE_SEN,
                    VoiceClipKind::HeroPressBkb => HERO_PRESS_BKB,
                    VoiceClipKind::HeroLowHp => HERO_LOW_HP,
                    VoiceClipKind::HeroNoTp => HERO_NO_TP,
                    VoiceClipKind::ItemAfford => ITEM_AFFORD,
                    VoiceClipKind::ItemTip => ITEM_TIP,
                }
            }

            #[cfg(test)]
            pub static ALL: [&[u8]; 38] = [
                GREETING,
                SOUND_ON,
                ROLE_CARRY,
                ROLE_MID,
                ROLE_OFFLANE,
                ROLE_SUP4,
                ROLE_SUP5,
                DRAFT_START,
                DRAFT_PICKED,
                START_GOLD,
                BOUNTY_SOON,
                WATER_SOON,
                WATER_SOON_NO_BOTTLE,
                WATER_SPAWN,
                WATER_SPAWN_NO_BOTTLE,
                POWER_SOON,
                POWER_SPAWN,
                LOTUS_SOON,
                LOTUS_SPAWN,
                WISDOM_SOON,
                WISDOM_SPAWN,
                TORMENTOR_SOON,
                TORMENTOR_SPAWN,
                ROSHAN_KILLED,
                AEGIS_EXPIRING,
                ROSHAN_WINDOW,
                ROSHAN_SPAWNED,
                ROSHAN_CONTROL,
                STACK_WINDOW,
                WARD_BUY_OBS,
                WARD_PLACE_OBS,
                WARD_BUY_SEN,
                WARD_PLACE_SEN,
                HERO_PRESS_BKB,
                HERO_LOW_HP,
                HERO_NO_TP,
                ITEM_AFFORD,
                ITEM_TIP,
            ];
        }
    };
}

define_voice_pack!(anime_clips, "anime");
define_voice_pack!(altushka_clips, "altushka");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CueTone {
    Info,
    Timing,
    Warning,
}

enum AudioCmd {
    PlayChime(CueTone),
    Speak(String, CueTone),
    SpeakSample(VoiceNarrator),
    ConfigureTts {
        rate_pct: i32,
        volume_pct: i32,
        narrator: VoiceNarrator,
    },
}

/// Non-blocking audio dispatcher for gentle WAV chimes, embedded Silero `baya` anime pack, and Windows TTS.
#[derive(Clone)]
pub struct AudioEngine {
    tx: Sender<AudioCmd>,
}

impl AudioEngine {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel::<AudioCmd>();
        let init_prefs = load_voice_prefs();
        std::thread::spawn(move || worker_loop(rx, init_prefs));
        Self { tx }
    }

    pub fn update_voice_config(&self, rate_pct: i32, volume_pct: i32, narrator: VoiceNarrator) {
        let _ = self.tx.send(AudioCmd::ConfigureTts {
            rate_pct: rate_pct.clamp(50, 150),
            volume_pct: volume_pct.clamp(0, 100),
            narrator,
        });
    }

    pub fn speak_sample(&self, narrator: VoiceNarrator, rate_pct: i32, volume_pct: i32) {
        self.update_voice_config(rate_pct, volume_pct, narrator);
        let _ = self.tx.send(AudioCmd::SpeakSample(narrator));
    }

    pub fn notify(&self, mode: AudioMode, tone: CueTone, text: &str) {
        match mode {
            AudioMode::Muted => {}
            AudioMode::Chime => {
                let _ = self.tx.send(AudioCmd::PlayChime(tone));
            }
            AudioMode::Voice => {
                let _ = self.tx.send(AudioCmd::Speak(text.to_string(), tone));
            }
        }
    }
}

/// Resolves any game alert or coach cue to its semantic clip identifier.
pub fn resolve_clip_kind(raw_text: &str) -> VoiceClipKind {
    let lower = raw_text.to_lowercase();
    if lower.contains("привет") {
        return VoiceClipKind::Greeting;
    }
    if lower.contains("звук включ") {
        return VoiceClipKind::SoundOn;
    }
    if lower.contains("выбрана роль") {
        if lower.contains("керри") {
            return VoiceClipKind::RoleCarry;
        }
        if lower.contains("мид") {
            return VoiceClipKind::RoleMid;
        }
        if lower.contains("оффлейн") || lower.contains("сложн") {
            return VoiceClipKind::RoleOfflane;
        }
        if lower.contains('4') {
            return VoiceClipKind::RoleSup4;
        }
        if lower.contains('5') {
            return VoiceClipKind::RoleSup5;
        }
    }
    if lower.contains("осталось") && lower.contains("золот") {
        return VoiceClipKind::StartGold;
    }
    if lower.contains("пик:") {
        return VoiceClipKind::DraftPicked;
    }
    if lower.contains("драфт") {
        return VoiceClipKind::DraftStart;
    }
    let soon_is_imminent = if lower.contains("через") {
        let secs_num = lower
            .split(|c: char| !c.is_ascii_digit())
            .filter(|p| !p.is_empty())
            .filter_map(|p| p.parse::<u32>().ok())
            .next();
        secs_num.map(|s| s <= 11).unwrap_or(false)
    } else {
        false
    };
    if lower.contains("руны воды") || lower.contains("руна воды") {
        let wants_bottle = lower.contains("bottle") || lower.contains("ботл");
        return if lower.contains("через") && !soon_is_imminent {
            if wants_bottle {
                VoiceClipKind::WaterSoon
            } else {
                VoiceClipKind::WaterSoonNoBottle
            }
        } else if wants_bottle {
            VoiceClipKind::WaterSpawn
        } else {
            VoiceClipKind::WaterSpawnNoBottle
        };
    }
    if lower.contains("руна усиления") {
        return if lower.contains("через") && !soon_is_imminent {
            VoiceClipKind::PowerSoon
        } else {
            VoiceClipKind::PowerSpawn
        };
    }
    if lower.contains("руны богатства") {
        return VoiceClipKind::BountySoon;
    }
    if lower.contains("лотос") {
        return if (lower.contains("через") || lower.contains("созреют")) && !soon_is_imminent {
            VoiceClipKind::LotusSoon
        } else {
            VoiceClipKind::LotusSpawn
        };
    }
    if lower.contains("мудрост") {
        return if lower.contains("через") && !soon_is_imminent {
            VoiceClipKind::WisdomSoon
        } else {
            VoiceClipKind::WisdomSpawn
        };
    }
    if lower.contains("терзатель") {
        return if lower.contains("через") && !soon_is_imminent {
            VoiceClipKind::TormentorSoon
        } else {
            VoiceClipKind::TormentorSpawn
        };
    }
    if lower.contains("рошан убит") {
        return VoiceClipKind::RoshanKilled;
    }
    if lower.contains("аегис закончится") {
        return VoiceClipKind::AegisExpiring;
    }
    if lower.contains("окно рошана") {
        return VoiceClipKind::RoshanWindow;
    }
    if lower.contains("гарантированно возродился") {
        return VoiceClipKind::RoshanSpawned;
    }
    if lower.contains("контроль рошана") {
        return VoiceClipKind::RoshanControl;
    }
    if lower.contains("стака") || lower.contains("стак") {
        return VoiceClipKind::StackWindow;
    }
    if lower.contains("observer") {
        return if lower.contains("купи") || lower.contains("возьми") {
            VoiceClipKind::WardBuyObs
        } else {
            VoiceClipKind::WardPlaceObs
        };
    }
    if lower.contains("sentry") {
        return if lower.contains("купи") || lower.contains("возьми") {
            VoiceClipKind::WardBuySen
        } else {
            VoiceClipKind::WardPlaceSen
        };
    }
    if lower.contains("bkb") || lower.contains("бкб") {
        return VoiceClipKind::HeroPressBkb;
    }
    if lower.contains("мало hp") || lower.contains("мало здоровья") {
        return VoiceClipKind::HeroLowHp;
    }
    if lower.contains("телепорт") || lower.contains("свитка тп") || lower.contains(" tp") || lower == "tp" {
        return VoiceClipKind::HeroNoTp;
    }
    if lower.contains("хватает на") {
        return VoiceClipKind::ItemAfford;
    }
    VoiceClipKind::ItemTip
}

/// Returns the pre-mastered embedded WAV clip for `Anime` (`baya`) or `Altushka` (`xenia`),
/// or `None` when the line carries dynamic hero/count tactical callouts (routed to live Russian TTS)
/// or when `Gryaznulka` is active.
pub fn resolve_embedded_clip(narrator: VoiceNarrator, raw_text: &str) -> Option<&'static [u8]> {
    let lower = raw_text.to_lowercase();
    if lower.contains("под руну")
        || lower.contains("поставил вард")
        || lower.contains("в наш лес")
        || lower.contains("в нашу тройку")
        || lower.contains("разбей смок")
        || lower.contains("мана-реген")
        || lower.contains("первый скилл")
        || lower.contains("заканчивается мана")
        || lower.contains("мало маны")
        || lower.contains("не хватает маны")
        || lower.contains("первый стак")
        || lower.contains(":55")
        || lower.contains("отвод на")
        || lower.contains(":17")
        || lower.contains(":47")
    {
        return None;
    }
    let kind = resolve_clip_kind(raw_text);
    match narrator {
        VoiceNarrator::Anime => Some(anime_clips::clip(kind)),
        VoiceNarrator::Altushka => Some(altushka_clips::clip(kind)),
        VoiceNarrator::Gryaznulka => None,
    }
}

/// Converts alert/notification headlines into clean, TTS-friendly Russian lines.
pub fn format_tts_line(narrator: VoiceNarrator, raw_text: &str) -> String {
    let mut clean = raw_text
        .replace('·', ",")
        .replace("Alt+R", "Альт Эр")
        .replace("Alt + R", "Альт Эр")
        .replace("BKB", "БэКаБэ")
        .replace("свитка ТП", "свитка телепорта")
        .replace("ТП", "телепорт")
        .replace("TP", "телепорт")
        .replace("HP", "хэпэ")
        .replace("MKB", "МКБ")
        .replace("Spirit Vessel", "Спирит Вессел")
        .replace("Silver Edge", "Сильвер Эдж")
        .replace("Shiva's Guard", "Шивас Гард")
        .replace("Battle Fury", "Батл Фьюри")
        .replace("Linken's Sphere", "Линку")
        .replace("Lotus Orb", "Лотус Орб")
        .replace("Heaven's Halberd", "Алебарду")
        .replace("Pipe of Insight", "Пайп")
        .replace("Crimson Guard", "Кримсон Гард")
        .replace("Force Staff", "Форс Стафф")
        .replace("Ghost Scepter", "Гост Скипетр")
        .replace("Black King Bar", "БэКаБэ")
        .replace("Observer Ward", "обсервер вард")
        .replace("Sentry Ward", "сентри вард")
        .replace("Observer", "обсервер")
        .replace("Quelling Blade", "Квелинг Блейд")
        .replace("Magic Stick", "Мэджик Стик")
        .replace("Magic Wand", "Мэджик Ванд")
        .replace("Blood Grenade", "блад гранату")
        .replace("Faerie Fire", "фейри фаер")
        .replace("Iron Branch", "веточку")
        .replace("Bottle", "ботл")
        .replace("Circlet", "цирклетку")
        .replace("Tango", "танго")
        .replace("Clarity", "кларити")
        .replace("Nullifier", "Нулифаер")
        .replace("Mjollnir", "Мьёльнир")
        .replace("Orchid", "Орчид")
        .replace("Eul's", "Еул")
        .replace("Blink", "Блинк")
        .replace("Skadi", "Скади")
        .replace("Dust", "Даст")
        .replace("Sentry", "Сентри")
        .replace(" з.", " золота")
        .replace(":55", "пятьдесят пятой секунде")
        .replace(":53", "пятьдесят третьей секунде")
        .replace(":47", "сорок седьмой секунде")
        .replace(":17", "семнадцатой секунде");

    // Natural Cyrillic phonetics for all Dota 2 heroes so WinRT Irina/Pavel pronounce every callout cleanly.
    const HERO_PHONETICS: &[(&str, &str, &str)] = &[
        ("Anti-Mage", "Антимаг", "Антимага"),
        ("Phantom Assassin", "Фантомка", "Фантомку"),
        ("Phantom Lancer", "Фантом Лансер", "Фантом Лансера"),
        ("Templar Assassin", "Темпларка", "Темпларку"),
        ("Shadow Fiend", "Шэдоу Финд", "Шэдоу Финда"),
        ("Shadow Shaman", "Шаман", "Шамана"),
        ("Shadow Demon", "Шэдоу Демон", "Шэдоу Демона"),
        ("Crystal Maiden", "Кристал Мэйден", "Кристал Мэйден"),
        ("Spirit Breaker", "Бара", "Бару"),
        ("Bounty Hunter", "Баунти Хантер", "Баунти Хантера"),
        ("Nyx Assassin", "Никс", "Никса"),
        ("Witch Doctor", "Вич Доктор", "Вич Доктора"),
        ("Nature's Prophet", "Фурион", "Фуриона"),
        ("Outworld Devourer", "Одэ", "Одэ"),
        ("Centaur Warrunner", "Кентавр", "Кентавра"),
        ("Wraith King", "Врейз Кинг", "Врейз Кинга"),
        ("Dragon Knight", "Драгон Найт", "Драгон Найта"),
        ("Chaos Knight", "Хаос Найт", "Хаос Найта"),
        ("Legion Commander", "Легионка", "Легионку"),
        ("Storm Spirit", "Шторм Спирит", "Шторм Спирита"),
        ("Ember Spirit", "Эмбер Спирит", "Эмбер Спирита"),
        ("Void Spirit", "Войд Спирит", "Войд Спирита"),
        ("Earth Spirit", "Эрт Спирит", "Эрт Спирита"),
        ("Faceless Void", "Войд", "Войда"),
        ("Drow Ranger", "Тракса", "Траксу"),
        ("Queen of Pain", "Квопа", "Квопу"),
        ("Vengeful Spirit", "Венга", "Венгу"),
        ("Skywrath Mage", "Скаймаг", "Скаймага"),
        ("Ancient Apparition", "Аппарат", "Аппарата"),
        ("Treant Protector", "Трент", "Трента"),
        ("Monkey King", "Манки Кинг", "Манки Кинга"),
        ("Troll Warlord", "Тролль", "Тролля"),
        ("Primal Beast", "Праймл Бист", "Праймл Биста"),
        ("Dark Willow", "Дарк Виллоу", "Дарк Виллоу"),
        ("Dark Seer", "Дарк Сир", "Дарк Сира"),
        ("Sand King", "Сэнд Кинг", "Сэнд Кинга"),
        ("Ring Master", "Рингмастер", "Рингмастера"),
        ("Death Prophet", "Банша", "Баншу"),
        ("Elder Titan", "Элдер Титан", "Элдер Титана"),
        ("Night Stalker", "Найт Сталкер", "Найт Сталкера"),
        ("Keeper of the Light", "Котл", "Котла"),
        ("Lone Druid", "Лон Друид", "Лон Друида"),
        ("Arc Warden", "Арк Варден", "Арк Вардена"),
        ("Ogre Magi", "Огр Маг", "Огра Мага"),
        ("Winter Wyvern", "Виверна", "Виверну"),
        ("Juggernaut", "Джаггернаут", "Джаггернаута"),
        ("Lifestealer", "Лайфстилер", "Лайфстилера"),
        ("Bloodseeker", "Бладсикер", "Бладсикера"),
        ("Bristleback", "Бристлбэк", "Бристлбэка"),
        ("Necrophos", "Некрофос", "Некрофоса"),
        ("Alchemist", "Алхимик", "Алхимика"),
        ("Morphling", "Морфлинг", "Морфлинга"),
        ("Underlord", "Андерлорд", "Андерлорда"),
        ("Dawnbreaker", "Донбрейкер", "Донбрейкера"),
        ("Earthshaker", "Шейкер", "Шейкера"),
        ("Clockwerk", "Клокверк", "Клокверка"),
        ("Tidehunter", "Тайдхантер", "Тайдхантера"),
        ("Timbersaw", "Тимбер", "Тимбера"),
        ("Omniknight", "Омникнайт", "Омникнайта"),
        ("Grimstroke", "Гримстроук", "Гримстроука"),
        ("Snapfire", "Снэпфайр", "Снэпфайр"),
        ("Windranger", "Винда", "Винду"),
        ("Terrorblade", "Террорблейд", "Террорблейда"),
        ("Gyrocopter", "Гирокоптер", "Гирокоптера"),
        ("Pangolier", "Пангольер", "Пангольера"),
        ("Broodmother", "Бруда", "Бруду"),
        ("Enchantress", "Энча", "Энчу"),
        ("Venomancer", "Веномансер", "Веномансера"),
        ("Batrider", "Бэтрайдер", "Бэтрайдера"),
        ("Disruptor", "Дизраптор", "Дизраптора"),
        ("Naga Siren", "Нага Сирена", "Нагу Сирену"),
        ("Brewmaster", "Брюмастер", "Брюмастера"),
        ("Beastmaster", "Бистмастер", "Бистмастера"),
        ("Centaur", "Кентавр", "Кентавра"),
        ("Hoodwink", "Худвинк", "Худвинка"),
        ("Silencer", "Сайленсер", "Сайленсера"),
        ("Abaddon", "Абаддон", "Абаддона"),
        ("Invoker", "Инвокер", "Инвокера"),
        ("Rubick", "Рубик", "Рубика"),
        ("Oracle", "Оракл", "Оракла"),
        ("Dazzle", "Даззл", "Даззла"),
        ("Warlock", "Варлок", "Варлока"),
        ("Phoenix", "Феникс", "Феникса"),
        ("Undying", "Андаинг", "Андаинга"),
        ("Mirana", "Мирана", "Мирану"),
        ("Magnus", "Магнус", "Магнуса"),
        ("Slardar", "Слардар", "Слардара"),
        ("Huskar", "Хускар", "Хускара"),
        ("Medusa", "Медуза", "Медузу"),
        ("Spectre", "Спектра", "Спектру"),
        ("Sniper", "Снайпер", "Снайпера"),
        ("Weaver", "Вивер", "Вивера"),
        ("Clinkz", "Клинкз", "Клинкза"),
        ("Tinker", "Тинкер", "Тинкера"),
        ("Leshrac", "Лешрак", "Лешрака"),
        ("Enigma", "Энигма", "Энигму"),
        ("Kunkka", "Кункка", "Кункку"),
        ("Pudge", "Пудж", "Пуджа"),
        ("Viper", "Вайпер", "Вайпера"),
        ("Slark", "Сларк", "Сларка"),
        ("Ursa", "Урса", "Урсу"),
        ("Riki", "Рики", "Рики"),
        ("Lion", "Лион", "Лиона"),
        ("Lich", "Лич", "Лича"),
        ("Bane", "Бэйн", "Бэйна"),
        ("Luna", "Луна", "Луну"),
        ("Lina", "Лина", "Лину"),
        ("Sven", "Свен", "Свена"),
        ("Puck", "Пак", "Пака"),
        ("Zeus", "Зевс", "Зевса"),
        ("Doom", "Дум", "Дума"),
        ("Lycan", "Ликан", "Ликана"),
        ("Marci", "Марси", "Марси"),
        ("Muerta", "Муэрта", "Муэрту"),
        ("Meepo", "Мипо", "Мипо"),
        ("Pugna", "Пугна", "Пугну"),
        ("Razor", "Разор", "Разора"),
        ("Jakiro", "Джакиро", "Джакиро"),
        ("Tiny", "Тини", "Тини"),
        ("Tusk", "Таск", "Таска"),
        ("Chen", "Чен", "Чена"),
        ("Kez", "Кез", "Кеза"),
        ("Axe", "Акс", "Акса"),
        ("Io", "Висп", "Виспа"),
    ];
    for &(en, nom, acc) in HERO_PHONETICS {
        let on_pat = format!("на {en}");
        if clean.contains(&on_pat) {
            clean = clean.replace(&on_pat, &format!("на {acc}"));
        }
        let vs_pat = format!("против {en}");
        if clean.contains(&vs_pat) {
            clean = clean.replace(&vs_pat, &format!("против {acc}"));
        }
        if clean.contains(en) {
            clean = clean.replace(en, nom);
        }
    }

    let _ = narrator;
    clean.trim().to_string()
}

fn worker_loop(rx: mpsc::Receiver<AudioCmd>, init_prefs: VoicePrefsCfg) {
    let info_wav = build_chime_wav(&[(587.33, 0.14, 0.22), (880.0, 0.22, 0.18)]);
    let timing_wav =
        build_chime_wav(&[(523.25, 0.13, 0.20), (659.25, 0.14, 0.20), (783.99, 0.24, 0.18)]);
    let warn_wav = build_chime_wav(&[(440.0, 0.14, 0.24), (349.23, 0.26, 0.24)]);

    #[cfg(windows)]
    let mut tts: Option<WindowsTtsPipe> = None;
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut active_sample_buf: Vec<u8> = Vec::new();
    let mut active_narrator = init_prefs.narrator;
    let mut active_rate_pct = init_prefs.rate_pct.clamp(50, 150);
    let mut active_volume_pct = init_prefs.volume_pct.clamp(0, 100);
    let mut sapi_synced = false;

    while let Ok(mut cmd) = rx.recv() {
        // Coalesce burst slider updates/clicks while keeping latest config + sample command.
        if matches!(cmd, AudioCmd::SpeakSample(_) | AudioCmd::ConfigureTts { .. }) {
            while let Ok(next) = rx.try_recv() {
                match next {
                    AudioCmd::ConfigureTts {
                        rate_pct,
                        volume_pct,
                        narrator,
                    } => {
                        active_narrator = narrator;
                        active_rate_pct = rate_pct;
                        active_volume_pct = volume_pct;
                        sapi_synced = false;
                        if matches!(cmd, AudioCmd::ConfigureTts { .. }) {
                            cmd = AudioCmd::ConfigureTts {
                                rate_pct,
                                volume_pct,
                                narrator,
                            };
                        }
                    }
                    AudioCmd::SpeakSample(_) => cmd = next,
                    other => {
                        cmd = other;
                        break;
                    }
                }
            }
        }

        match cmd {
            AudioCmd::PlayChime(tone) => {
                let buf = match tone {
                    CueTone::Info => &info_wav,
                    CueTone::Timing => &timing_wav,
                    CueTone::Warning => &warn_wav,
                };
                stop_wav_playback();
                play_wav_memory(buf);
                std::thread::sleep(std::time::Duration::from_millis(120));
            }
            AudioCmd::ConfigureTts {
                rate_pct,
                volume_pct,
                narrator,
            } => {
                active_narrator = narrator;
                active_rate_pct = rate_pct;
                active_volume_pct = volume_pct;
                sapi_synced = false;
                if volume_pct == 0 {
                    stop_wav_playback();
                    #[cfg(windows)]
                    if let Some(ref mut engine) = tts {
                        let _ = engine.send_raw("__CANCEL__");
                    }
                }
                if narrator == VoiceNarrator::Gryaznulka {
                    #[cfg(windows)]
                    {
                        let (sapi_rate, gender, pitch) = sapi_params(narrator, rate_pct);
                        if tts.is_none() {
                            tts = WindowsTtsPipe::spawn().ok();
                        }
                        if let Some(ref mut engine) = tts {
                            sapi_synced = engine.send_raw(&format!(
                                "__CFG__:{sapi_rate}:{volume_pct}:{gender}:{pitch}"
                            ));
                        }
                    }
                }
            }
            AudioCmd::Speak(text, _tone) => {
                if active_volume_pct == 0 {
                    continue;
                }
                if let Some(clip) = resolve_embedded_clip(active_narrator, &text) {
                    let wav = process_wav_pcm(clip, active_rate_pct, active_volume_pct);
                    stop_wav_playback();
                    play_wav_memory(&wav);
                    continue;
                }

                stop_wav_playback();
                let spoken_line = format_tts_line(active_narrator, &text);
                #[cfg(windows)]
                {
                    if tts.is_none() {
                        tts = WindowsTtsPipe::spawn().ok();
                        sapi_synced = false;
                    }
                    if let Some(ref mut engine) = tts {
                        if !sapi_synced {
                            let (sapi_rate, gender, pitch) =
                                sapi_params(active_narrator, active_rate_pct);
                            sapi_synced = engine.send_raw(&format!(
                                "__CFG__:{sapi_rate}:{active_volume_pct}:{gender}:{pitch}"
                            ));
                        }
                    }
                    let spoken = tts
                        .as_mut()
                        .map(|engine| engine.speak(&spoken_line))
                        .unwrap_or(false);
                    if !spoken {
                        tts = None;
                        sapi_synced = false;
                    }
                }
                #[cfg(not(windows))]
                let _ = spoken_line;
            }
            AudioCmd::SpeakSample(narrator) => {
                if active_volume_pct == 0 {
                    stop_wav_playback();
                    #[cfg(windows)]
                    if let Some(ref mut engine) = tts {
                        let _ = engine.send_raw("__CANCEL__");
                    }
                    continue;
                }
                if let Some(clip) = resolve_embedded_clip(narrator, "Привет") {
                    #[cfg(windows)]
                    if let Some(ref mut engine) = tts {
                        let _ = engine.send_raw("__CANCEL__");
                    }
                    let wav = process_wav_pcm(clip, active_rate_pct, active_volume_pct);
                    play_wav_async(&mut active_sample_buf, wav);
                    continue;
                }

                stop_wav_playback();
                let sample_text = "Грязнулька на связи! Следи за рунами и не забывай про хук.";
                #[cfg(windows)]
                {
                    if tts.is_none() {
                        tts = WindowsTtsPipe::spawn().ok();
                        sapi_synced = false;
                    }
                    if let Some(ref mut engine) = tts {
                        if !sapi_synced {
                            let (sapi_rate, gender, pitch) = sapi_params(narrator, active_rate_pct);
                            sapi_synced = engine.send_raw(&format!(
                                "__CFG__:{sapi_rate}:{active_volume_pct}:{gender}:{pitch}"
                            ));
                        }
                        if !engine.send_raw(&format!("__SAMPLE__:{sample_text}")) {
                            tts = None;
                            sapi_synced = false;
                        }
                    }
                }
                #[cfg(not(windows))]
                let _ = sample_text;
            }
        }
    }

    stop_wav_playback();
    drop(active_sample_buf);
}

fn sapi_params(narrator: VoiceNarrator, rate_pct: i32) -> (i32, &'static str, &'static str) {
    let base_rate = ((rate_pct - 100) as f32 / 10.0).round() as i32;
    match narrator {
        VoiceNarrator::Gryaznulka => (base_rate.clamp(-10, 10), "Male", "0.90"),
        VoiceNarrator::Anime => (base_rate.clamp(-10, 10), "Female", "1.12"),
        VoiceNarrator::Altushka => (base_rate.clamp(-10, 10), "Female", "1.03"),
    }
}

struct ParsedWavPcm<'a> {
    sample_rate: u32,
    channels: u16,
    bits_per_sample: u16,
    data: &'a [u8],
}

fn parse_wav_pcm(wav: &[u8]) -> Option<ParsedWavPcm<'_>> {
    if wav.len() < 44 || &wav[0..4] != b"RIFF" || &wav[8..12] != b"WAVE" {
        return None;
    }
    let mut pos = 12usize;
    let mut sample_rate = 0u32;
    let mut channels = 0u16;
    let mut bits_per_sample = 0u16;
    while pos + 8 <= wav.len() {
        let id = [wav[pos], wav[pos + 1], wav[pos + 2], wav[pos + 3]];
        let sz =
            u32::from_le_bytes([wav[pos + 4], wav[pos + 5], wav[pos + 6], wav[pos + 7]]) as usize;
        let start = pos + 8;
        let end = start.saturating_add(sz).min(wav.len());
        if &id == b"fmt " && start + 16 <= end {
            channels = u16::from_le_bytes([wav[start + 2], wav[start + 3]]);
            sample_rate = u32::from_le_bytes([
                wav[start + 4],
                wav[start + 5],
                wav[start + 6],
                wav[start + 7],
            ]);
            bits_per_sample = u16::from_le_bytes([wav[start + 14], wav[start + 15]]);
        } else if &id == b"data" && sample_rate > 0 && channels > 0 {
            return Some(ParsedWavPcm {
                sample_rate,
                channels,
                bits_per_sample,
                data: &wav[start..end],
            });
        }
        pos = start.saturating_add(sz + (sz & 1));
    }
    None
}

fn encode_mono_wav_16(sample_rate: u32, samples: &[i16]) -> Vec<u8> {
    let data_bytes = (samples.len() * 2) as u32;
    let riff_size = 36 + data_bytes;
    let mut wav = Vec::with_capacity(44 + data_bytes as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&riff_size.to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&sample_rate.to_le_bytes());
    wav.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_bytes.to_le_bytes());
    for &s in samples {
        wav.extend_from_slice(&s.to_le_bytes());
    }
    wav
}

/// Applies volume scaling (`0..100`) and pitch-preserving WSOLA speech tempo (`50..150`)
/// while passing `rate_pct == 100` untouched so the embedded studio voice keeps full clarity.
pub fn process_wav_pcm(wav: &[u8], rate_pct: i32, volume_pct: i32) -> Vec<u8> {
    let rate = rate_pct.clamp(50, 150);
    let vol = volume_pct.clamp(0, 100);
    if rate == 100 && vol == 100 {
        return wav.to_vec();
    }
    let Some(parsed) = parse_wav_pcm(wav) else {
        return wav.to_vec();
    };
    if parsed.bits_per_sample != 16 || parsed.channels != 1 {
        return wav.to_vec();
    }

    let gain = vol as f32 / 100.0;
    let src: Vec<f32> = parsed
        .data
        .chunks_exact(2)
        .map(|b| i16::from_le_bytes([b[0], b[1]]) as f32)
        .collect();
    if src.is_empty() {
        return wav.to_vec();
    }

    let out_f32 = if rate == 100 {
        src
    } else {
        time_stretch_wsola(&src, parsed.sample_rate, rate as f32 / 100.0)
    };

    let pcm: Vec<i16> = out_f32
        .into_iter()
        .map(|v| (v * gain).round().clamp(-32767.0, 32767.0) as i16)
        .collect();
    encode_mono_wav_16(parsed.sample_rate, &pcm)
}

/// Verhelst-Roelands (1993) WSOLA speech tempo scaler: correlates each candidate window against
/// the unwindowed natural continuation of the previous frame so pitch phase stays locked without
/// metallic comb filtering when altering playback speed.
fn time_stretch_wsola(src: &[f32], sample_rate: u32, speed: f32) -> Vec<f32> {
    let win_len = ((sample_rate as usize / 30).clamp(320, 1400)) & !1;
    if src.len() <= win_len + 8 {
        return src.to_vec();
    }
    let syn_hop = win_len / 2;
    let max_lag = ((sample_rate as usize / 90).clamp(48, 360)) as isize;

    let hann: Vec<f32> = (0..win_len)
        .map(|i| {
            let phase = 2.0 * std::f32::consts::PI * (i as f32) / (win_len as f32);
            0.5 * (1.0 - phase.cos())
        })
        .collect();

    let est_out = ((src.len() as f32) / speed).ceil() as usize + win_len + syn_hop;
    let mut out = vec![0.0f32; est_out];
    let mut norm = vec![0.0f32; est_out];

    // Copy opening frame aligned to t=0
    for i in 0..win_len {
        out[i] += src[i] * hann[i];
        norm[i] += hann[i];
    }

    let max_valid = (src.len() - win_len) as isize;
    let mut prev_best: usize = 0;
    let mut out_pos = syn_hop;
    let mut in_nominal = (syn_hop as f32) * speed;

    while (in_nominal.round() as usize) + win_len <= src.len() && out_pos + win_len < out.len() {
        let nominal = in_nominal.round() as isize;
        let lo = (nominal - max_lag).max(0).min(max_valid);
        let hi = (nominal + max_lag).min(max_valid).max(lo);
        let ref_pos = (prev_best + syn_hop).min(src.len() - win_len);

        let mut e_ref = 0.0f32;
        let mut ref_count = 0usize;
        for k in (0..win_len).step_by(4) {
            let rv = src[ref_pos + k];
            e_ref += rv * rv;
            ref_count += 1;
        }
        let mean_power = e_ref / (ref_count.max(1) as f32);

        let mut best_pos = nominal.clamp(lo, hi) as usize;
        if mean_power >= 900.0 && lo < hi {
            // Stage 1: coarse correlation scan (cand stride 2, sample stride 4)
            let mut coarse_pos = best_pos;
            let mut best_score = f32::NEG_INFINITY;
            for cand in (lo..=hi).step_by(2) {
                let c = cand as usize;
                let mut dot = 0.0f32;
                let mut e_in = 0.0f32;
                for k in (0..win_len).step_by(4) {
                    let rv = src[ref_pos + k];
                    let iv = src[c + k];
                    dot += rv * iv;
                    e_in += iv * iv;
                }
                let cos_sim = if e_in > 1.0 {
                    dot / (e_ref * e_in).sqrt()
                } else {
                    0.0
                };
                let dist_pen = 0.0002 * ((cand - nominal).abs() as f32 / max_lag.max(1) as f32);
                let score = cos_sim - dist_pen;
                if score > best_score {
                    best_score = score;
                    coarse_pos = c;
                }
            }

            // Stage 2: 1-sample refinement around the coarse winner at full resolution
            let mut e_ref_full = 0.0f32;
            for k in 0..win_len {
                let rv = src[ref_pos + k];
                e_ref_full += rv * rv;
            }
            let r_lo = (coarse_pos as isize - 2).max(lo);
            let r_hi = (coarse_pos as isize + 2).min(hi);
            let mut refine_score = f32::NEG_INFINITY;
            for cand in r_lo..=r_hi {
                let c = cand as usize;
                let mut dot = 0.0f32;
                let mut e_in = 0.0f32;
                for k in 0..win_len {
                    let rv = src[ref_pos + k];
                    let iv = src[c + k];
                    dot += rv * iv;
                    e_in += iv * iv;
                }
                let cos_sim = if e_in > 1.0 && e_ref_full > 1.0 {
                    dot / (e_ref_full * e_in).sqrt()
                } else {
                    0.0
                };
                let dist_pen = 0.0002 * ((cand - nominal).abs() as f32 / max_lag.max(1) as f32);
                let score = cos_sim - dist_pen;
                if score > refine_score {
                    refine_score = score;
                    best_pos = c;
                }
            }
        }

        for i in 0..win_len {
            let w = hann[i];
            out[out_pos + i] += src[best_pos + i] * w;
            norm[out_pos + i] += w;
        }
        prev_best = best_pos;
        out_pos += syn_hop;
        in_nominal += (syn_hop as f32) * speed;
    }

    let final_len = (out_pos + syn_hop).min(out.len());
    // Leading syn_hop preserves unwindowed attack; overlap region divides by ~1.0 Hann sum;
    // trailing syn_hop keeps its natural Hann fade-out without division noise.
    for i in 0..syn_hop.min(final_len) {
        out[i] = src[i];
    }
    for i in syn_hop..out_pos.min(final_len) {
        if norm[i] > 1e-4 {
            out[i] /= norm[i];
        }
    }
    out.truncate(final_len);
    out
}

/// Synthesizes a smooth 16-bit PCM WAV buffer in memory with soft exponential decay.
fn build_chime_wav(notes: &[(f32, f32, f32)]) -> Vec<u8> {
    const SAMPLE_RATE: u32 = 22050;
    let mut samples: Vec<i16> = Vec::new();

    for &(freq, duration_sec, amplitude) in notes {
        let count = (SAMPLE_RATE as f32 * duration_sec) as usize;
        for i in 0..count {
            let t = i as f32 / SAMPLE_RATE as f32;
            let attack = (t / 0.012).min(1.0);
            let decay = (-t * 7.5).exp();
            let fundamental = (2.0 * std::f32::consts::PI * freq * t).sin();
            let overtone = 0.25 * (2.0 * std::f32::consts::PI * freq * 2.0 * t).sin();
            let sample = (fundamental + overtone) * attack * decay * amplitude;
            samples.push((sample.clamp(-0.95, 0.95) * i16::MAX as f32) as i16);
        }
    }

    encode_mono_wav_16(SAMPLE_RATE, &samples)
}

#[cfg(windows)]
#[link(name = "winmm")]
unsafe extern "system" {
    fn PlaySoundW(psz_sound: *const u8, hmod: isize, fdw_sound: u32) -> i32;
}

#[cfg(windows)]
fn stop_wav_playback() {
    let _ = unsafe { PlaySoundW(std::ptr::null(), 0, 0) };
}

#[cfg(not(windows))]
fn stop_wav_playback() {}

#[cfg(windows)]
fn play_wav_memory(wav: &[u8]) {
    const SND_NODEFAULT: u32 = 0x0002;
    const SND_MEMORY: u32 = 0x0004;

    let _ = unsafe { PlaySoundW(wav.as_ptr(), 0, SND_MEMORY | SND_NODEFAULT) };
}

#[cfg(not(windows))]
fn play_wav_memory(_wav: &[u8]) {}

#[cfg(windows)]
fn play_wav_async(slot: &mut Vec<u8>, wav: Vec<u8>) {
    const SND_ASYNC: u32 = 0x0001;
    const SND_NODEFAULT: u32 = 0x0002;
    const SND_MEMORY: u32 = 0x0004;

    // Must halt any async winmm read before mutating or dropping `slot`.
    stop_wav_playback();
    *slot = wav;
    let _ = unsafe { PlaySoundW(slot.as_ptr(), 0, SND_MEMORY | SND_ASYNC | SND_NODEFAULT) };
}

#[cfg(not(windows))]
fn play_wav_async(slot: &mut Vec<u8>, wav: Vec<u8>) {
    *slot = wav;
}

#[cfg(windows)]
struct WindowsTtsPipe {
    child: std::process::Child,
    stdin: std::process::ChildStdin,
}

#[cfg(windows)]
impl WindowsTtsPipe {
    fn spawn() -> Result<Self, std::io::Error> {
        use std::os::windows::process::CommandExt;
        use std::process::{Command, Stdio};

        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let ps_script = concat!(
            "[Console]::InputEncoding = [System.Text.Encoding]::UTF8; ",
            "$useWinRt = $false; ",
            "try { ",
            "  Add-Type -AssemblyName System.Runtime.WindowsRuntime -ErrorAction Stop; ",
            "  [void][Windows.Media.SpeechSynthesis.SpeechSynthesizer, Windows.Media.SpeechSynthesis, ContentType=WindowsRuntime]; ",
            "  $asTaskGen = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' })[0]; ",
            "  $w = New-Object Windows.Media.SpeechSynthesis.SpeechSynthesizer; ",
            "  $ruW = @([Windows.Media.SpeechSynthesis.SpeechSynthesizer]::AllVoices | Where-Object { $_.Language -like 'ru*' }); ",
            "  if ($ruW.Count -gt 0) { $w.Voice = $ruW[0]; $useWinRt = $true } ",
            "} catch { $useWinRt = $false } ",
            "$sp = $null; $s = $null; $ruS = @(); ",
            "if (-not $useWinRt) { ",
            "  Add-Type -AssemblyName System.Speech; ",
            "  $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; ",
            "  $s.Rate = 1; $s.Volume = 80; ",
            "  $ru = [System.Globalization.CultureInfo]'ru-RU'; ",
            "  $ruS = @($s.GetInstalledVoices($ru) | Where-Object { $_.Enabled }); ",
            "  if ($ruS.Count -gt 0) { $s.SelectVoice($ruS[0].VoiceInfo.Name) }; ",
            "} ",
            "$curVol = 0.8; $curRate = 1.05; $curPitch = 1.05; ",
            "while (($line = [Console]::In.ReadLine()) -ne $null) { ",
            "  if ($line -eq '__CANCEL__') { ",
            "    if ($sp) { try { $sp.Stop() } catch {} } ",
            "    if ($s) { try { $s.SpeakAsyncCancelAll() } catch {} } ",
            "  } elseif ($line.StartsWith('__CFG__:')) { ",
            "    $p = $line.Split(':'); ",
            "    if ($p.Length -ge 4) { ",
            "      try { ",
            "        $r = [int]$p[1]; $v = [int]$p[2]; ",
            "        $wantFem = ($p[3] -eq 'Female'); ",
            "        $pVal = if ($p.Length -ge 5) { [double]$p[4] } else { 1.0 }; ",
            "        if ($useWinRt) { ",
            "          $curRate = [Math]::Max(0.6, [Math]::Min(1.8, 1.04 + $r * 0.06)); ",
            "          $curVol = [Math]::Max(0.0, [Math]::Min(1.0, $v / 100.0)); ",
            "          $curPitch = [Math]::Max(0.75, [Math]::Min(1.35, $pVal)); ",
            "          $w.Options.SpeakingRate = $curRate; $w.Options.AudioVolume = $curVol; $w.Options.AudioPitch = $curPitch; ",
            "          $gWant = if ($wantFem) { 'Female' } else { 'Male' }; ",
            "          $m = $ruW | Where-Object { $_.Gender -eq $gWant } | Select-Object -First 1; ",
            "          if ($m) { $w.Voice = $m } ",
            "        } else { ",
            "          $s.Rate = $r; $s.Volume = $v; ",
            "          $want = if ($wantFem) { [System.Speech.Synthesis.VoiceGender]::Female } else { [System.Speech.Synthesis.VoiceGender]::Male }; ",
            "          $m = $ruS | Where-Object { $_.VoiceInfo.Gender -eq $want } | Select-Object -First 1; ",
            "          if ($m) { $s.SelectVoice($m.VoiceInfo.Name) } ",
            "        } ",
            "      } catch {} ",
            "    } ",
            "  } else { ",
            "    $async = $line.StartsWith('__SAMPLE__:'); ",
            "    $txt = if ($async) { $line.Substring(11).Trim() } else { $line.Trim() }; ",
            "    if ($txt.Length -gt 0) { ",
            "      if ($useWinRt) { ",
            "        try { ",
            "          if ($sp) { try { $sp.Stop() } catch {} } ",
            "          $op = $w.SynthesizeTextToStreamAsync($txt); ",
            "          $mTask = $asTaskGen.MakeGenericMethod([Windows.Media.SpeechSynthesis.SpeechSynthesisStream]); ",
            "          $task = $mTask.Invoke($null, @($op)); $task.Wait(-1) | Out-Null; $st = $task.Result; ",
            "          $io = [System.IO.WindowsRuntimeStreamExtensions]::AsStreamForRead($st); ",
            "          $ms = New-Object System.IO.MemoryStream; $io.CopyTo($ms); $ms.Position = 0; ",
            "          $sp = New-Object System.Media.SoundPlayer($ms); ",
            "          if ($async) { $sp.Play() } else { $sp.PlaySync() } ",
            "        } catch {} ",
            "      } else { ",
            "        try { if ($async) { $s.SpeakAsyncCancelAll(); $s.SpeakAsync($txt) | Out-Null } else { $s.Speak($txt) } } catch {} ",
            "      } ",
            "    } ",
            "  } ",
            "}"
        );

        let mut child = Command::new("powershell")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-WindowStyle",
                "Hidden",
                "-Command",
                ps_script,
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()?;

        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::BrokenPipe, "no stdin"))?;

        Ok(Self { child, stdin })
    }

    fn speak(&mut self, text: &str) -> bool {
        let clean = text.replace(['\r', '\n'], " ");
        self.send_raw(&clean)
    }

    fn send_raw(&mut self, line: &str) -> bool {
        use std::io::Write;
        if let Ok(Some(_)) = self.child.try_wait() {
            return false;
        }
        writeln!(self.stdin, "{line}").is_ok() && self.stdin.flush().is_ok()
    }
}

#[cfg(windows)]
impl Drop for WindowsTtsPipe {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_embedded_clips_are_valid_24k_wav_and_mapped() {
        for clip in anime_clips::ALL.iter().chain(altushka_clips::ALL.iter()) {
            let parsed = parse_wav_pcm(clip).expect("embedded clip must be valid PCM WAV");
            assert_eq!(parsed.sample_rate, 24000);
            assert_eq!(parsed.channels, 1);
            assert_eq!(parsed.bits_per_sample, 16);
            assert!(parsed.data.len() > 24000, "clip unexpectedly short");
        }

        let cases: &[(&str, VoiceClipKind)] = &[
            ("Приветик", VoiceClipKind::Greeting),
            ("Звук включён", VoiceClipKind::SoundOn),
            ("Выбрана роль: Керри", VoiceClipKind::RoleCarry),
            ("Выбрана роль: Мид", VoiceClipKind::RoleMid),
            ("Выбрана роль: Оффлейн", VoiceClipKind::RoleOfflane),
            ("Выбрана роль: Поз. 4", VoiceClipKind::RoleSup4),
            ("Выбрана роль: Поз. 5", VoiceClipKind::RoleSup5),
            ("Руны воды (под Bottle) через 15 секунд", VoiceClipKind::WaterSoon),
            ("Руны воды через 15 секунд", VoiceClipKind::WaterSoonNoBottle),
            ("Руны воды (под Bottle) через 3 секунды", VoiceClipKind::WaterSpawn),
            ("Руны воды — наполни Bottle!", VoiceClipKind::WaterSpawn),
            ("Руны воды на реке!", VoiceClipKind::WaterSpawnNoBottle),
            ("Руна усиления через 20 секунд", VoiceClipKind::PowerSoon),
            ("Руна усиления появилась!", VoiceClipKind::PowerSpawn),
            ("Руны богатства через 15 секунд", VoiceClipKind::BountySoon),
            ("Лотосы созреют через 20 секунд", VoiceClipKind::LotusSoon),
            ("Лотосы готовы в пруду!", VoiceClipKind::LotusSpawn),
            ("Руна мудрости через 20 секунд", VoiceClipKind::WisdomSoon),
            ("Руна мудрости появилась!", VoiceClipKind::WisdomSpawn),
            ("Терзатель через 25 секунд", VoiceClipKind::TormentorSoon),
            ("Терзатель появился (15:00)!", VoiceClipKind::TormentorSpawn),
            ("Рошан убит · Аегис 5:00", VoiceClipKind::RoshanKilled),
            ("Аегис закончится через 30 секунд!", VoiceClipKind::AegisExpiring),
            ("Окно Рошана открыто (5–8 мин)", VoiceClipKind::RoshanWindow),
            ("Рошан гарантированно возродился!", VoiceClipKind::RoshanSpawned),
            ("Контроль Рошана (Alt+R после килла)", VoiceClipKind::RoshanControl),
            ("Окно стака — ударь на :53", VoiceClipKind::StackWindow),
            ("Купи Observer Ward и поставь: Мид ХГ", VoiceClipKind::WardBuyObs),
            ("Поставь Observer Ward: Руна мида", VoiceClipKind::WardPlaceObs),
            ("Купи Sentry Ward и поставь: Блок отвода бот", VoiceClipKind::WardBuySen),
            ("Поставь Sentry Ward: Утёс у реки", VoiceClipKind::WardPlaceSen),
            ("Прожми BKB или выходи!", VoiceClipKind::HeroPressBkb),
            ("Критически мало HP!", VoiceClipKind::HeroLowHp),
            ("Нет свитка телепорта!", VoiceClipKind::HeroNoTp),
            ("Хватает на Battle Fury (4100 з.)", VoiceClipKind::ItemAfford),
            ("Осталось 250 золота — накопи на быстрый Bottle", VoiceClipKind::StartGold),
            ("Осталось 80 золота — докупи Blood Grenade или Sentry на линию!", VoiceClipKind::StartGold),
            ("Собери Spirit Vessel против Huskar", VoiceClipKind::ItemTip),
            ("Пик: Juggernaut", VoiceClipKind::DraftPicked),
            ("Драфт · Мид", VoiceClipKind::DraftStart),
        ];

        for &(raw, expected_kind) in cases {
            assert_eq!(resolve_clip_kind(raw), expected_kind, "for `{raw}`");
            let baya = resolve_embedded_clip(VoiceNarrator::Anime, raw).unwrap();
            let xenia = resolve_embedded_clip(VoiceNarrator::Altushka, raw).unwrap();
            assert!(!baya.is_empty());
            assert!(!xenia.is_empty());
            assert!(!std::ptr::eq(baya, xenia));
            assert!(resolve_embedded_clip(VoiceNarrator::Gryaznulka, raw).is_none());
            let gryaz = format_tts_line(VoiceNarrator::Gryaznulka, raw);
            assert!(!gryaz.is_empty());
        }

        // Dynamic hero/cast callouts must route to spoken TTS for ALL narrators (no ItemTip mis-clip!)
        let dynamic_lines = [
            "Аккуратно! Lion пропал на 34с — возможно, уже идёт на мид под руну!",
            "Внимание! Crystal Maiden зашёл в наш лес — возможно, поставил вард!",
            "Собери команду, разбей смок и выйди на Anti-Mage — 3 врагов на топе!",
            "Мало маны! Вайпер, на первый скилл осталось 4 выстрела — докупи мана-реген!",
        ];
        for line in dynamic_lines {
            assert!(resolve_embedded_clip(VoiceNarrator::Anime, line).is_none());
            assert!(resolve_embedded_clip(VoiceNarrator::Altushka, line).is_none());
            assert!(resolve_embedded_clip(VoiceNarrator::Gryaznulka, line).is_none());
            let spoken = format_tts_line(VoiceNarrator::Anime, line);
            assert!(!spoken.contains("Anti-Mage") && !spoken.contains("Lion"));
        }
    }

    #[test]
    fn wav_volume_and_wsola_speed_scaling_preserve_valid_riff() {
        let base = altushka_clips::GREETING;
        let orig = parse_wav_pcm(base).unwrap();

        let half_vol = process_wav_pcm(base, 100, 50);
        let pv = parse_wav_pcm(&half_vol).unwrap();
        assert_eq!(pv.data.len(), orig.data.len());

        let slightly_fast = process_wav_pcm(base, 108, 100);
        let p108 = parse_wav_pcm(&slightly_fast).unwrap();
        assert!(p108.data.len() < orig.data.len() && p108.data.len() > orig.data.len() * 8 / 10);

        let fast = process_wav_pcm(base, 130, 80);
        let pf = parse_wav_pcm(&fast).unwrap();
        assert!(pf.data.len() < p108.data.len());

        let slow = process_wav_pcm(base, 75, 80);
        let ps = parse_wav_pcm(&slow).unwrap();
        assert!(ps.data.len() > orig.data.len());
    }
}
