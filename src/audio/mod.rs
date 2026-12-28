use std::sync::mpsc::{self, Sender};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoiceNarrator {
    Vasiliy,
    Irina,
    Anime,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CueTone {
    Info,
    Timing,
    Warning,
}

enum AudioCmd {
    PlayChime(CueTone),
    Speak(String, CueTone),
    SpeakSample(String),
    ConfigureTts {
        rate: i32,
        volume: i32,
        narrator: VoiceNarrator,
    },
}

/// Non-blocking audio dispatcher for gentle WAV chimes and Windows SAPI voice speech.
#[derive(Clone)]
pub struct AudioEngine {
    tx: Sender<AudioCmd>,
}

impl AudioEngine {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel::<AudioCmd>();
        std::thread::spawn(move || worker_loop(rx));
        Self { tx }
    }

    pub fn update_voice_config(&self, rate_pct: i32, volume_pct: i32, narrator: VoiceNarrator) {
        let base_rate = ((rate_pct - 100) as f32 / 10.0).round() as i32;
        let rate = match narrator {
            VoiceNarrator::Anime => (base_rate + 2).clamp(-10, 10),
            _ => base_rate.clamp(-10, 10),
        };
        let volume = volume_pct.clamp(0, 100);
        let _ = self.tx.send(AudioCmd::ConfigureTts {
            rate,
            volume,
            narrator,
        });
    }

    pub fn speak_sample(&self, narrator: VoiceNarrator, rate_pct: i32, volume_pct: i32) {
        self.update_voice_config(rate_pct, volume_pct, narrator);
        let line = match narrator {
            VoiceNarrator::Vasiliy => "Василий на связи. Следи за рунами и крипами.",
            VoiceNarrator::Irina => "Ирина на связи. Подскажу все тайминги матча.",
            VoiceNarrator::Anime => {
                "Приветик, семпай! Твоя аниме-тренерша на связи, тащим катку без фида!"
            }
        };
        let _ = self.tx.send(AudioCmd::SpeakSample(line.to_string()));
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

/// Converts alert/notification headlines into clean, TTS-friendly Russian lines,
/// adding playful anime-style phrasing when `VoiceNarrator::Anime` is active.
pub fn format_tts_line(narrator: VoiceNarrator, raw_text: &str) -> String {
    let clean = raw_text
        .replace('·', ",")
        .replace("Alt+R", "Альт Эр")
        .replace("Alt + R", "Альт Эр")
        .replace("BKB", "БКБ")
        .replace("TP", "телепорт")
        .replace("HP", "здоровья")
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
        .replace("Black King Bar", "БКБ")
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
        .replace("Orchid Malevolence", "Орчид")
        .replace("Orchid", "Орчид")
        .replace("Bloodthorn", "Бладторн")
        .replace("Eul's Scepter of Divinity", "Еул")
        .replace("Eul's Scepter", "Еул")
        .replace("Eul's", "Еул")
        .replace("Wind Waker", "Винд Вейкер")
        .replace("Blink Dagger", "Блинк Даггер")
        .replace("Blink", "Блинк")
        .replace("Eye of Skadi", "Скади")
        .replace("Skadi", "Скади")
        .replace("Assault Cuirass", "Кирасу")
        .replace("Scythe of Vyse", "Хекс")
        .replace("Gleipnir", "Глейпнир")
        .replace("Harpoon", "Гарпун")
        .replace("Echo Sabre", "Эхо Саблю")
        .replace("Refresher Orb", "Рефрешер")
        .replace("Refresher", "Рефрешер")
        .replace("Aeon Disk", "Аеон Диск")
        .replace("Abyssal Blade", "Абиссал")
        .replace("Satanic", "Сатаник")
        .replace("Daedalus", "Дэдалус")
        .replace("Butterfly", "Бабочку")
        .replace("Heart of Tarrasque", "Тараску")
        .replace("Kaya and Sange", "Каю и Саншу")
        .replace("Sange and Yasha", "Саншу и Яшу")
        .replace("Yasha and Kaya", "Яшу и Каю")
        .replace("Mage Slayer", "Мэйдж Слейер")
        .replace("Phylactery", "Филактерию")
        .replace("Khanda", "Ханду")
        .replace("Solar Crest", "Солар Крест")
        .replace("Vladmir's Offering", "Владимир")
        .replace("Mekansm", "Меку")
        .replace("Guardian Greaves", "Гривсы")
        .replace("Arcane Boots", "Арканы")
        .replace("Power Treads", "ПТ")
        .replace("Phase Boots", "Фэйзы")
        .replace("Tranquil Boots", "Транквилы")
        .replace("Boots of Travel", "Травела")
        .replace("Hand of Midas", "Мидас")
        .replace("Diffusal Blade", "Дифуза")
        .replace("Disperser", "Дисперсер")
        .replace("Desolator", "Дезолятор")
        .replace("Monkey King Bar", "МКБ")
        .replace("Shadow Blade", "Лотар")
        .replace("Witch Blade", "Вич Блейд")
        .replace("Parasma", "Паразму")
        .replace("Rod of Atos", "Атос")
        .replace("Eternal Shroud", "Шрауд")
        .replace("Octarine Core", "Октарин")
        .replace("Veil of Discord", "Вейл")
        .replace("Blade Mail", "Блэйдмэйл")
        .replace("Vanguard", "Вангард")
        .replace("Urn of Shadows", "Урну")
        .replace("Falcon Blade", "Фалькон")
        .replace("Bracer", "Брейсер")
        .replace("Wraith Band", "Рэйф Бэнд")
        .replace("Null Talisman", "Нулик")
        .replace("Soul Ring", "Соул Ринг")
        .replace("Smoke of Deceit", "смок")
        .replace("Town Portal Scroll", "телепорт")
        .replace("Dust", "Даст")
        .replace("Sentry", "Сентри")
        .replace("Aghanim's Scepter", "Аганим")
        .replace("Aghanim's Shard", "Шард")
        .replace("Aether Lens", "Линза")
        .replace("Glimmer Cape", "Глиммер")
        .replace("Hurricane Pike", "Пику")
        .replace("Manta Style", "Манту")
        .replace("Armlet", "Армлет")
        .replace("Radiance", "Радианс")
        .replace("Juggernaut", "Джаггернаута")
        .replace("Shadow Fiend", "Шэдоу Финда")
        .replace("Huskar", "Хускара")
        .replace("Bristleback", "Бристлбэка")
        .replace("Necrophos", "Некрофоса")
        .replace("Phantom Assassin", "Фантомку")
        .replace("Phantom Lancer", "Пэ Эл")
        .replace("Alchemist", "Алхимика")
        .replace("Morphling", "Морфлинга")
        .replace("Lifestealer", "Лайфстилера")
        .replace("Oracle", "Оракла")
        .replace("Dazzle", "Даззла")
        .replace("Abaddon", "Абаддона")
        .replace("Pudge", "Пуджа")
        .replace("Riki", "Рики")
        .replace("Bounty Hunter", "Баунти Хантера")
        .replace("Nyx Assassin", "Никса")
        .replace("Lion", "Лиона")
        .replace("Axe", "Акса")
        .replace("Ursa", "Урсу")
        .replace("Slark", "Сларка")
        .replace("Viper", "Вайпера")
        .replace("Sniper", "Снайпера")
        .replace("Invoker", "Инвокера")
        .replace("Earthshaker", "Шейкера")
        .replace("Storm Spirit", "Шторма")
        .replace("Void Spirit", "Войд Спирита")
        .replace("Ember Spirit", "Эмбера")
        .replace("Techies", "Течиса")
        .replace("Kunkka", "Кункку")
        .replace("Ogre Magi", "Огра")
        .replace("Shadow Shaman", "Шамана")
        .replace("Witch Doctor", "Вич Доктора")
        .replace("Dragon Knight", "ДК")
        .replace("Slardar", "Слардара")
        .replace("Tidehunter", "Тайда")
        .replace("Enigma", "Энигму")
        .replace("Rubick", "Рубика")
        .replace("Tinker", "Тинкера")
        .replace("Mars", "Марса")
        .replace("Doom", "Дума")
        .replace("Zeus", "Зевса")
        .replace("Puck", "Пака")
        .replace("Anti-Mage", "Антимага")
        .replace("Arc Warden", "Арк Вардена")
        .replace("Bane", "Бейна")
        .replace("Batrider", "Батрайдера")
        .replace("Beastmaster", "Бистмастера")
        .replace("Bex & Bogg", "Бекс")
        .replace("Bex", "Бекс")
        .replace("Bloodseeker", "Бладсикера")
        .replace("Brewmaster", "Брюмастера")
        .replace("Broodmother", "Бруду")
        .replace("Centaur Warrunner", "Кентавра")
        .replace("Chaos Knight", "ЦК")
        .replace("Chen", "Чена")
        .replace("Clinkz", "Клинкза")
        .replace("Clockwerk", "Клока")
        .replace("Crystal Maiden", "ЦМку")
        .replace("Dark Seer", "Дарк Сира")
        .replace("Dark Willow", "Вилку")
        .replace("Dawnbreaker", "Валору")
        .replace("Death Prophet", "Баншу")
        .replace("Disruptor", "Дизраптора")
        .replace("Drow Ranger", "Дровку")
        .replace("Earth Spirit", "Земелю")
        .replace("Elder Titan", "Титана")
        .replace("Enchantress", "Энчу")
        .replace("Faceless Void", "Войда")
        .replace("Grimstroke", "Гримстроука")
        .replace("Gyrocopter", "Гиро")
        .replace("Hoodwink", "Белку")
        .replace("Jakiro", "Джакиро")
        .replace("Keeper of the Light", "Котла")
        .replace("Kez", "Кеза")
        .replace("Largo", "Ларго")
        .replace("Legion Commander", "Легу")
        .replace("Leshrac", "Лешрака")
        .replace("Lich", "Лича")
        .replace("Lina", "Лину")
        .replace("Lone Druid", "Друида")
        .replace("Luna", "Луну")
        .replace("Lycan", "Ликана")
        .replace("Magnus", "Магнуса")
        .replace("Marci", "Марси")
        .replace("Medusa", "Медузу")
        .replace("Meepo", "Мипо")
        .replace("Mirana", "Мирану")
        .replace("Monkey King", "МК")
        .replace("Muerta", "Муэрту")
        .replace("Naga Siren", "Нагу")
        .replace("Nature's Prophet", "Фуриона")
        .replace("Night Stalker", "Баланара")
        .replace("Omniknight", "Омника")
        .replace("Outworld Destroyer", "ОД")
        .replace("Pangolier", "Пангольера")
        .replace("Phoenix", "Феникса")
        .replace("Primal Beast", "Праймал Биста")
        .replace("Pugna", "Пугну")
        .replace("Queen of Pain", "Квопу")
        .replace("Razor", "Разора")
        .replace("Ring Master", "Рингмастера")
        .replace("Ringmaster", "Рингмастера")
        .replace("Sand King", "Сэнд Кинга")
        .replace("Shadow Demon", "ШД")
        .replace("Silencer", "Сайленсера")
        .replace("Skywrath Mage", "Ская")
        .replace("Snapfire", "Бабку")
        .replace("Spectre", "Спектру")
        .replace("Spirit Breaker", "Бару")
        .replace("Sven", "Свена")
        .replace("Templar Assassin", "Темпларку")
        .replace("Terrorblade", "Террорблейда")
        .replace("Timbersaw", "Тимбера")
        .replace("Tiny", "Тини")
        .replace("Treant Protector", "Трента")
        .replace("Troll Warlord", "Тролля")
        .replace("Tusk", "Туска")
        .replace("Underlord", "Питлорда")
        .replace("Undying", "Зомби")
        .replace("Vengeful Spirit", "Венгу")
        .replace("Venomancer", "Веника")
        .replace("Visage", "Визажа")
        .replace("Warlock", "Варлока")
        .replace("Weaver", "Вивера")
        .replace("Windranger", "ВРку")
        .replace("Winter Wyvern", "Виверну")
        .replace("Wraith King", "ВК")
        .replace(" з.", " золота")
        .trim()
        .to_string();

    if narrator != VoiceNarrator::Anime {
        return clean;
    }

    let lower = raw_text.to_lowercase();
    if lower.contains("руны воды") && lower.contains("через") {
        return format!("Семпай, {clean}! Не забудь наполнить бутылочку на миду, хлюп-хлюп!");
    }
    if lower.contains("руны воды") {
        return "Водичка на реке появилась! Беги пить, иначе вражеский мидер всё выхлебает!".to_string();
    }
    if lower.contains("руна усиления") && lower.contains("через") {
        return format!("Внимание, {clean}! Толкни пачку и готовься забрать хасту или двойной урон!");
    }
    if lower.contains("руна усиления") {
        return "Руна усиления на реке! Хватай её быстрее и делай главный аниме-камбэк!".to_string();
    }
    if lower.contains("руны богатства") {
        return format!("Золотишко само себя не подберёт, семпай! {clean}!");
    }
    if lower.contains("лотос") && lower.contains("через") {
        return format!("Цветочки лотоса скоро расцветут! {clean}, забирай вкусняшку на линии!");
    }
    if lower.contains("лотос") {
        return "Лотосы уже в пруду! Ням-ням, халявное лечение и мана ждут тебя!".to_string();
    }
    if lower.contains("мудрост") && lower.contains("через") {
        return format!("Не прогуливай уроки, семпай! {clean}, беги за опытом!");
    }
    if lower.contains("мудрост") {
        return "Руна мудрости появилась! Забирай опыт, чтобы стать самым умным на карте!".to_string();
    }
    if lower.contains("терзатель") && lower.contains("через") {
        return format!("Босс скоро проснётся! {clean}, собирай пати на шард!");
    }
    if lower.contains("терзатель") {
        return "Терзатель появился! Время собрать команду и выбить халявный шард!".to_string();
    }
    if lower.contains("рошан убит") {
        return "Минус Рошан! Аегис на пять минут — теперь ты бессмертный протагонист!".to_string();
    }
    if lower.contains("аегис закончится") {
        return "Ой-ой, Аегис протухнет через тридцать секунд! Не фидь под вышкой, семпай!".to_string();
    }
    if lower.contains("окно рошана") {
        return "Окно Рошана открылось! Может, он уже прячется в логове, пора проверить!".to_string();
    }
    if lower.contains("гарантированно возродился") {
        return "Рошан точно возродился! Хватай смок и покажи, кто тут главный!".to_string();
    }
    if lower.contains("контроль рошана") {
        return "Пятнадцать минут на часах! Поглядывай на Рошана, если убьёте — жми Альт Эр!".to_string();
    }
    if lower.contains("стака") || lower.contains("стак") {
        return "Скоро минута! Ударь лесных крипов на пятьдесят третьей секунде, будет жирный стак!".to_string();
    }
    if lower.contains("купи") && lower.contains("observer") {
        return format!("Темно как в подземелье! {clean}! Точку я подсветила жёлтым!");
    }
    if lower.contains("поставь observer") || lower.contains("возьми observer") {
        return format!("Пора обновить вижн, семпай! {clean}, смотри на жёлтую метку!");
    }
    if lower.contains("купи sentry") {
        return format!("Кажется, враги подглядывают! {clean}, я отметила место синим!");
    }
    if lower.contains("поставь sentry") {
        return format!("Пора сломать им глаза! {clean}, смотри на синюю метку!");
    }
    if lower.contains("bkb") || lower.contains("бкб") {
        return "Ааа, жми БКБ скорее, иначе отправишься в таверну раньше времени!".to_string();
    }
    if lower.contains("мало hp") || lower.contains("мало здоровья") {
        return "Осторожно, совсем мало здоровья! Отступай, герой аниме не должен так умирать!".to_string();
    }
    if lower.contains("телепорт") || lower.contains("tp") {
        return "Куда без телепорта? Купи свиток телепорта, иначе не успеешь на важную драку!".to_string();
    }
    if lower.contains("хватает на") {
        return format!("Ура-ура! {clean}! Пора закупаться и становиться сильнее!");
    }
    if lower.contains("осталось") && lower.contains("золот") {
        return format!("Семпай, не забудь про карманные деньги! {clean}");
    }
    if lower.contains("собери") || lower.contains("носи") {
        return format!("Хитрая тактика! {clean}!");
    }
    if lower.contains("пик:") || lower.contains("драфт") {
        return format!("Отличный выбор! {clean}! Вперёд к лёгким пэтээсам!");
    }
    if lower.contains("звук включ") {
        return "Хи-хи, звук снова с тобой, семпай!".to_string();
    }

    format!("Семпай, {clean}!")
}

fn worker_loop(rx: mpsc::Receiver<AudioCmd>) {
    let info_wav = build_chime_wav(&[(587.33, 0.14, 0.22), (880.0, 0.22, 0.18)]);
    let timing_wav = build_chime_wav(&[(523.25, 0.13, 0.20), (659.25, 0.14, 0.20), (783.99, 0.24, 0.18)]);
    let warn_wav = build_chime_wav(&[(440.0, 0.14, 0.24), (349.23, 0.26, 0.24)]);

    #[cfg(windows)]
    let mut tts: Option<WindowsTtsPipe> = None;
    let mut active_narrator = VoiceNarrator::Vasiliy;

    for cmd in rx {
        match cmd {
            AudioCmd::PlayChime(tone) => {
                let buf = match tone {
                    CueTone::Info => &info_wav,
                    CueTone::Timing => &timing_wav,
                    CueTone::Warning => &warn_wav,
                };
                play_wav_memory(buf);
                std::thread::sleep(std::time::Duration::from_millis(120));
            }
            AudioCmd::ConfigureTts {
                rate,
                volume,
                narrator,
            } => {
                active_narrator = narrator;
                let (gender, pitch) = match narrator {
                    VoiceNarrator::Vasiliy => ("Male", "-12%"),
                    VoiceNarrator::Irina => ("Female", "+0%"),
                    VoiceNarrator::Anime => ("Female", "+20%"),
                };
                #[cfg(windows)]
                {
                    if tts.is_none() {
                        tts = WindowsTtsPipe::spawn().ok();
                    }
                    if let Some(ref mut engine) = tts {
                        let _ = engine.send_raw(&format!("__CFG__:{rate}:{volume}:{gender}:{pitch}"));
                    }
                }
                #[cfg(not(windows))]
                let _ = (rate, volume, gender, pitch);
            }
            AudioCmd::Speak(text, tone) => {
                let spoken_line = format_tts_line(active_narrator, &text);
                #[cfg(windows)]
                {
                    if tts.is_none() {
                        tts = WindowsTtsPipe::spawn().ok();
                    }
                    let spoken = tts
                        .as_mut()
                        .map(|engine| engine.speak(&spoken_line))
                        .unwrap_or(false);
                    if !spoken {
                        tts = None;
                        let buf = match tone {
                            CueTone::Info => &info_wav,
                            CueTone::Timing => &timing_wav,
                            CueTone::Warning => &warn_wav,
                        };
                        play_wav_memory(buf);
                    }
                }
                #[cfg(not(windows))]
                {
                    let _ = (spoken_line, tone);
                }
            }
            AudioCmd::SpeakSample(text) => {
                #[cfg(windows)]
                {
                    if tts.is_none() {
                        tts = WindowsTtsPipe::spawn().ok();
                    }
                    if let Some(ref mut engine) = tts {
                        let clean = text.replace(['\r', '\n'], " ");
                        if !engine.send_raw(&format!("__SAMPLE__:{clean}")) {
                            tts = None;
                        }
                    }
                }
                #[cfg(not(windows))]
                let _ = text;
            }
        }
    }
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

    let data_bytes = (samples.len() * 2) as u32;
    let riff_size = 36 + data_bytes;
    let mut wav = Vec::with_capacity(44 + data_bytes as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&riff_size.to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes()); // PCM header size
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM format
    wav.extend_from_slice(&1u16.to_le_bytes()); // mono
    wav.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    wav.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes()); // block align
    wav.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_bytes.to_le_bytes());
    for s in samples {
        wav.extend_from_slice(&s.to_le_bytes());
    }
    wav
}

#[cfg(windows)]
fn play_wav_memory(wav: &[u8]) {
    #[link(name = "winmm")]
    unsafe extern "system" {
        fn PlaySoundW(psz_sound: *const u8, hmod: isize, fdw_sound: u32) -> i32;
    }
    const SND_ASYNC: u32 = 0x0001;
    const SND_NODEFAULT: u32 = 0x0002;
    const SND_MEMORY: u32 = 0x0004;

    // Wait briefly so PlaySoundW does not drop the buffer before reading async header,
    // or play synchronously inside the dedicated audio worker thread.
    let _ = unsafe { PlaySoundW(wav.as_ptr(), 0, SND_MEMORY | SND_NODEFAULT) };
    let _ = SND_ASYNC;
}

#[cfg(not(windows))]
fn play_wav_memory(_wav: &[u8]) {}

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
            "Add-Type -AssemblyName System.Speech; ",
            "$s = New-Object System.Speech.Synthesis.SpeechSynthesizer; ",
            "$s.Rate = 1; ",
            "$s.Volume = 80; ",
            "$ru = [System.Globalization.CultureInfo]'ru-RU'; ",
            "$ruVoices = @($s.GetInstalledVoices($ru) | Where-Object { $_.Enabled }); ",
            "if ($ruVoices.Count -gt 0) { $s.SelectVoice($ruVoices[0].VoiceInfo.Name) }; ",
            "$pitch = '+0%'; ",
            "while (($line = [Console]::In.ReadLine()) -ne $null) { ",
            "  if ($line.StartsWith('__CFG__:')) { ",
            "    $p = $line.Split(':'); ",
            "    if ($p.Length -ge 4) { ",
            "      try { $s.Rate = [int]$p[1]; $s.Volume = [int]$p[2]; ",
            "        if ($p.Length -ge 5) { $pitch = $p[4] } ",
            "        $want = if ($p[3] -eq 'Female') { [System.Speech.Synthesis.VoiceGender]::Female } else { [System.Speech.Synthesis.VoiceGender]::Male }; ",
            "        $matched = $ruVoices | Where-Object { $_.VoiceInfo.Gender -eq $want } | Select-Object -First 1; ",
            "        if ($matched) { $s.SelectVoice($matched.VoiceInfo.Name) } elseif ($ruVoices.Count -gt 0) { $s.SelectVoice($ruVoices[0].VoiceInfo.Name) } ",
            "      } catch {} ",
            "    } ",
            "  } elseif ($line.StartsWith('__SAMPLE__:')) { ",
            "    $txt = $line.Substring(11).Trim(); ",
            "    if ($txt.Length -gt 0) { ",
            "      try { $esc = [System.Security.SecurityElement]::Escape($txt); $ssml = \"<speak version='1.0' xmlns='http://www.w3.org/2001/10/synthesis' xml:lang='ru-RU'><prosody pitch='$pitch'>$esc</prosody></speak>\"; $s.SpeakAsyncCancelAll(); $s.SpeakSsmlAsync($ssml) | Out-Null } catch { try { $s.SpeakAsync($txt) | Out-Null } catch {} } ",
            "    } ",
            "  } elseif ($line.Trim().Length -gt 0) { ",
            "    try { $esc = [System.Security.SecurityElement]::Escape($line.Trim()); $ssml = \"<speak version='1.0' xmlns='http://www.w3.org/2001/10/synthesis' xml:lang='ru-RU'><prosody pitch='$pitch'>$esc</prosody></speak>\"; $s.SpeakSsml($ssml) } catch { try { $s.Speak($line.Trim()) } catch {} } ",
            "  } ",
            "}"
        );

        let mut child = Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", ps_script])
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
    fn anime_voice_lines_cover_all_categories_cleanly() {
        let samples = [
            "Руны воды через 15 секунд",
            "Руны воды на реке!",
            "Руна усиления через 20 секунд",
            "Руна усиления появилась!",
            "Руны богатства через 15 секунд",
            "Лотосы созреют через 20 секунд",
            "Лотосы готовы в пруду!",
            "Руна мудрости через 20 секунд",
            "Руна мудрости появилась!",
            "Терзатель через 25 секунд",
            "Терзатель появился (15:00)!",
            "Рошан убит · Аегис 5:00",
            "Аегис закончится через 30 секунд!",
            "Окно Рошана открыто (5–8 мин)",
            "Рошан гарантированно возродился!",
            "Контроль Рошана (Alt+R после килла)",
            "Окно стака — ударь на :53",
            "Купи Observer Ward и поставь: Мид ХГ",
            "Поставь Observer Ward: Руна мида",
            "Купи Sentry Ward и поставь: Блок отвода бот",
            "Поставь Sentry Ward: Утёс у реки",
            "Прожми BKB или выходи!",
            "Критически мало HP!",
            "Нет свитка телепорта!",
            "Хватает на Battle Fury (4100 з.)",
            "Осталось 250 золота — накопи на быстрый Bottle",
            "Собери Spirit Vessel против Huskar — у него много лечения",
            "Пик: Juggernaut",
            "Звук включён",
        ];

        for raw in samples {
            let anime = format_tts_line(VoiceNarrator::Anime, raw);
            let normal = format_tts_line(VoiceNarrator::Irina, raw);
            assert!(!anime.is_empty(), "empty anime line for {raw}");
            assert!(!normal.is_empty(), "empty normal line for {raw}");
            assert!(!anime.contains('·'), "uncleaned dot in {anime}");
            assert!(!anime.contains("Alt+R"), "uncleaned Alt+R in {anime}");
            assert_ne!(
                anime,
                format!("Семпай, {normal}!"),
                "expected dedicated anime phrasing for {raw}, got fallback: {anime}"
            );
        }
    }
}
