# AGENT_GUIDE.md — Подробное руководство по архитектуре DotaBuster

Этот документ предназначен для разработчиков и AI-агентов, которые будут поддерживать, дорабатывать и тестировать проект **DotaBuster**.

---

## 1. Общая идея и технологический стек

**DotaBuster** — Windows-приложение на **Rust** (edition 2021), которое:
1. Принимает JSON-пакеты **Dota 2 Game State Integration (GSI)** по локальному HTTP.
2. Загружает статистику меты, контрпики, популярные сборки и иконки из **OpenDota API** и **Steam CDN** с локальным дисковым кэшем.
3. Рассчитывает таймеры карты, рекомендации по драфту, прокачке способностей и покупке предметов под текущую роль и стадию матча.
4. Отображает главный интерфейс на **egui / eframe (`0.31`)** и отдельные нативные **Win32 Layered Windows** (`WS_EX_LAYERED | WS_EX_TOPMOST`) поверх Dota 2 без перехвата кликов игры (и с отдельной кликабельной мини-панелью).

Основные зависимости ([Cargo.toml](Cargo.toml)):
- `eframe = "0.31"` (внутри `egui`) — GUI главного окна и мини-режима.
- `tiny_http = "0.12"` — встроенный HTTP POST-сервер для приёма GSI.
- `serde`, `serde_json` — разбор GSI JSON и кэша OpenDota / пула героев.
- `image = "0.25"` (PNG) — декодирование PNG-иконок и ресайз 3D-рендеров героев.
- `ab_glyph = "0.2"` — программная растеризация шрифтов (`Segoe UI` / `Segoe UI Bold`) прямо в BGRA-буфер Win32-оверлеев.
- `winreg = "0.56"`, `windows-sys = "0.59"` — поиск Steam в реестре, HTTPS-запросы через `WinHTTP`, layered-окна GDI/User32 и глобальные хоткеи.

---

## 2. Карта файлов и модулей

```
src/
├── main.rs            # Точка входа, GUI, шрифты Windows (Segoe UI), запуск GSI-сервера и eframe
├── gsi/
│   ├── mod.rs         # Экспорт server и types
│   ├── server.rs      # HTTP POST слушатель 127.0.0.1:47520, SharedGsiState, Condvar
│   └── types.rs       # GsiPayload и нормализованный NormalizedGameState + парсинг фаз/слотов/драфта
├── steam/
│   └── mod.rs         # Поиск Steam, libraryfolders.vdf, запись gamestate_integration_dotabuster.cfg, режим экрана
├── meta/
│   └── mod.rs         # OpenDota API + Steam CDN (WinHttp), кэш в %LOCALAPPDATA%\DotaBuster\cache, иконки
├── coach/
│   ├── mod.rs         # Роли, таймеры карты, RoleAlertPolicy, NotificationDispatch, RoshanTracker, SkillAdvisor, MatchSimulator
│   ├── heroes.rs      # Встроенный каталог 128 героев Dota 2 (ALL_HEROES), роли, BuildStyle, алиасы поиска (ру/en/сленг)
│   ├── build.rs       # Стадийные сборки (Start/Early/Mid/Late + situational_items), 5v5 анализ и контр-предметы
│   ├── draft.rs       # Подбор героев в драфте, пул 15 героев на роль, контрпики, HeroPoolPrefs (%LOCALAPPDATA%\DotaBuster\hero_pool.json)
│   └── wards.rs       # Ролевой советник по вардингу (WardAdvisor) и авто-очистка после установки варда
├── vision/
│   └── mod.rs         # Компьютерное зрение по клиентской области Dota 2: топбар, таргет, миникарта, пропавшие враги и варды
├── overlay/
│   └── mod.rs         # Отдельный поток Win32: 5 layered окон (Toast/HUD, Доска тренера, Dock-пилюля, Сборка, Миникарта, Меню)
├── audio/
│   └── mod.rs         # Офлайн-пакеты (Anime/Altushka, 36×2 WAV) + Verhelst-Roelands WSOLA + play_wav_async + System.Speech TTS (Грязнулька)
└── ui/
    ├── mod.rs         # DotaBusterApp, LiveCoachCore, воркер коуча, темы, Аккаунт, вкладки интерфейса и предпрослушивание ползунков
    └── visuals.rs     # AppTheme (5 палитр), AvatarFrame, NickBadge, BannerBackground, векторные иконки, слайдеры и превью
assets/
├── badges/            # 6 PNG-значков у ника (badge_aa/axe/rapier/roshan/void/wk.png)
└── voice/
    ├── altushka/      # 36 вшитых WAV-клипов Silero TTS (xenia, 24 kHz mono PCM)
    └── anime/         # 36 вшитых WAV-клипов Silero TTS (baya, 24 kHz mono PCM)
```

---

## 3. Потоковая модель и обмен данными

При запуске приложения работают **6 потоков / групп потоков**:

1. **Главный GUI-поток (`eframe`)** (`src/main.rs`, `src/ui/mod.rs`)
   - Отрисовывает окно `DotaBuster` (`1080×700`, минимум `360×160`) или компактное мини-окно (`390×178`).
   - В `DotaBusterApp::update()` забирает снимок из `Arc<Mutex<LiveCoachCore>>`, синхронизирует пользовательские настройки (`role`, `overlay_toasts`, `overlay_scale_pct`, `overlay_opacity_pct`, `board_hotkey`, `voice_*`, и др.), передаёт `pending_actions` и вызывает `core.step()`.

2. **Поток GSI HTTP-сервера (`spawn_gsi_server`, `src/gsi/server.rs`)**
   - Слушает `127.0.0.1:47520` (`DEFAULT_GSI_PORT`).
   - Проверяет лимит тела (`2 МБ`) и токен `auth.token == "dotabuster_local_v1"` (`GSI_AUTH_TOKEN`), если он передан.
   - Преобразует сырой `GsiPayload` в `NormalizedGameState::from_raw(...)`.
   - Сохраняет состояние в `SharedGsiState::latest`, увеличивает `packet_seq`, будит подписчиков через `packet_notify.notify_all()` и запрашивает перерисовку UI (`ctx.request_repaint()`).

3. **Фоновый поток тренера (`spawn_coach_worker`, `src/ui/mod.rs`)**
   - Критически важен для работы в бою: **даже если главное окно свёрнуто или перекрыто Dota 2**, `eframe::update()` Windows может вызывать реже, поэтому `spawn_coach_worker` ждёт `wait_for_packet_or_timeout(200ms)` и сам вызывает `core.step()`.
   - Внутри `LiveCoachCore::step()`:
     - Читает события горячих клавиш / кликов Dock-панели через `overlay.poll_hotkeys()`.
     - Сбрасывает состояние при смене `map.matchid` (`RoshanTracker`, `NotificationDispatch`, `SkillAdvisor`, `notified_item_afford`).
     - Выбирает активное состояние: реальное из GSI (если в матче — автоматически останавливает симулятор) или `MatchSimulator`, если включён тест.
     - Вызывает `evaluate_match()`, `analyze_live_build()`, `dispatch_live_alerts()`, `sync_in_game_hud()` и `sync_coach_board()`.

4. **Поток обновления метаданных + 4 воркера иконок (`MetaService::new`, `src/meta/mod.rs`)**
   - Сразу при старте синхронно читает локальный JSON-кэш (UI на первом кадре не пустой) и догружает недостающих героев из каталога.
   - Фоном опрашивает OpenDota по HTTPS (`winhttp_get_bytes` -> `api.opendota.com`):
     - `/api/heroStats` — TTL 6 часов (`hero_stats.json`)
     - `/api/constants/items` — TTL 24 часа (`constants_items.json`)
     - `/api/heroes/{id}/itemPopularity` и `/api/heroes/{id}/matchups` — TTL 12 часов (`build_{id}.json`, `matchups_{id}.json`)
   - Пул из 4 потоков качает и кэширует PNG из `cdn.cloudflare.steamstatic.com` в `%LOCALAPPDATA%\DotaBuster\cache\{items,heroes,models,abilities}`. Рендеры моделей сжимаются до `220px` для экономии памяти и времени декодирования.

5. **Поток Win32-оверлея (`OverlayController::new`, `src/overlay/mod.rs`)**
   - Общается с UI/коучем через два lock-free/non-blocking канала `mpsc`: `OverlayCmd` (внутрь) и `HotkeyEvent` (наружу).
   - Создаёт 3 popup layered-окна и обрабатывает цикл Windows-сообщений (`PeekMessageW` + `WM_HOTKEY`).

6. **Поток аудио (`AudioEngine::new`, `src/audio/mod.rs`)**
   - Генерирует 3 чистых 16-bit PCM WAV-сигнала (`CueTone::{Info, Timing, Warning}`) и воспроизводит их через `winmm::PlaySoundW`.
   - Поддерживает 3 диктора `VoiceNarrator`: `Anime` (`baya`, 36 вшитых `24 kHz` WAV в `assets/voice/anime/`), `Altushka` (`xenia`, 36 вшитых `24 kHz` WAV в `assets/voice/altushka/`) и `Gryaznulka` (скрытый фоновый `powershell` процесс с `System.Speech.Synthesis.SpeechSynthesizer`).
   - Встроенный тайм-стретч `time_stretch_wsola()` (Verhelst–Roelands WSOLA) меняет темп речи в диапазоне `50%–150%` без искажения высоты тона и фазы; сэмплы предпрослушивания в Настройках запускаются неблокирующе через `play_wav_async()` (`SND_ASYNC`) с немедленным прерыванием `stop_wav_playback()`.

---

## 4. Подробнее о ключевых подсистемах

### 4.1. Steam и GSI (`src/steam/mod.rs`)
- Читает путь Steam из реестра Windows (`HKCU\Software\Valve\Steam`, `HKLM\...`) и парсит `steamapps\libraryfolders.vdf` (VDF parser без сторонних зависимостей).
- В каждой библиотеке проверяет наличие `steamapps\common\dota 2 beta\game\dota\cfg` и приоритезирует ту установку, где реально существует `game\bin\win64\dota2.exe`.
- Генерирует `gamestate_integration_dotabuster.cfg` со всеми нужными секциями (`map`, `player`, `hero`, `abilities`, `items`, `events`, `draft`, `roshan`, `neutralitems` и др., отключён только `wearables`).
- Проверяет режим видео (полноэкранный режим блокирует показ оверлеев `WS_EX_TOPMOST`, поэтому UI предупреждает, если обнаружен `ExclusiveFullscreen`).

### 4.2. Логика тренера, таймеров и прокачки (`src/coach/mod.rs`)
- **Ролевая фильтрация (`RoleAlertPolicy`)**:
  - `Mid` получает уведомления о рунах воды (`2:00`, `4:00`) и усиления (`6:00+` каждые 2 мин), **лотусы отключены**.
  - `Carry`, `Offlane`, `Support4`, `Support5` получают уведомления о лотусах (`3:00+` каждые 3 мин) и руне мудрости (`7:00+` каждые 7 мин), **мидовые руны воды/усиления и спам рунами богатства отключены**; саппорты и оффлейн дополнительно получают подсказки по стакам (`:53`), саппорты — по покупке бесплатных Observer Ward.
- **Рошан и Аегис (`RoshanTracker`)**:
  - Автоматически запускает таймер Аегиса (5 минут) и окна респавна (5–8 минут, 8–11 минут после смерти) по трём независимым сигналам GSI: `roshan.alive == false`, `map.roshan_state == "respawning"`, события `events` (`roshan_killed` / `aegis_picked_up`) и появление `item_aegis` в инвентаре героя. Запасной ручной триггер — глобальная клавиша `Alt + R`.
- **Прокачка способностей (`SkillAdvisor`)**:
  - Сверяет `hero.level` и `hero.ability_points`, соблюдает правила Dota 2 (`max_basic_rank_for_level = ((lvl + 1) / 2).clamp(1, 4)`, `max_ult_rank_for_level`: недоступно до 6 уровня, макс. 1 на 6–11, 2 на 12–17, 3 на 18+), отфильтровывает таланты (`special_bonus`), врождённые пассивки (`innate`), аганим/шард/портал и проверяет, не упёрлась ли способность уже в потолок для текущего уровня.

### 4.3. Анализатор сборок и драфта (`src/coach/build.rs`, `src/coach/draft.rs`, `src/coach/heroes.rs`)
- `heroes.rs` содержит каталог `ALL_HEROES` (атрибут, дальность боя, допустимые роли, стиль сборки `BuildStyle`, русско-английские алиасы вроде `сф`, `пудж`, `вк`).
- `build.rs`:
  1. Определяет стадию игры (`MatchBuildStage`: `Start`, `Early`, `Mid`, `Late`) по времени, уровню и наличию сапога / крупного слота (`>= 2200` золота).
  2. Совмещает статистику `itemPopularity` из OpenDota с ролевым шаблоном `BuildStyle` и отсеивает дешёвые компоненты / дубликаты.
  3. Вычёркивает уже купленные предметы (`owned`) и вычисляет следующий рекомендуемый слот (`next_item`). Если золота хватает на ключевой предмет (`>= 2000`), срабатывает уведомление «Хватает на ...».
  4. Анализирует 5v5 драфт врагов и союзников (невидимость, много магии/берста, хил/реген, иллюзии, жёсткий контроль, иллюзионисты/эскейпы) и подмешивает ситуативные контр-предметы (BKB, MKB, Lotus, Force Staff, Spirit Vessel, Dust, Glimmer и т.д.).
- `draft.rs` объединяет винрейт/пики OpenDota, матрицу матчапов и локальные предпочтения пользователя `HeroPoolPrefs` (`%LOCALAPPDATA%\DotaBuster\hero_pool.json` — «Мои герои» с сердечком и список «Не предлагать»).

### 4.4. Нативные Win32-оверлеи (`src/overlay/mod.rs`)
- Рендеринг выполнен вручную на CPU в `Canvas` (`BGRA` premultiplied alpha) через **GDI `CreateDIBSection` + `UpdateLayeredWindow`** — без создания тяжелого второго GPU/WebView контекста, с нулевой задержкой и 100% поддержкой прозрачности.
- Окна:
  1. `hwnd_toast` (`DotaBusterOverlayWnd`, базово `504px` × высота контента): **WS_EX_TRANSPARENT** полностью пропускает клики мыши в Dota 2. Содержит компактную HUD-полосу (время, 2 ближайших таймера, статус выкупа/Рошана, КДА, добитые крипы и темп фарма), пилюлю прокачки скилла и тематический тост с иконкой. Масштабируется на `user_scale` (`0.5–1.5`) и `win_alpha` (`25%–100%`).
  2. `hwnd_board` (`DotaBusterBoardWnd`, `860×316`): 3-колоночная «Доска тренера» (совет/скилл | сборка/нейтралка | темп фарма/выкуп/угрозы), включаемая горячей клавишей (`Тильда (~)`, `Alt + X` или `F9`) или кнопкой на мини-панели.
  3. `hwnd_dock` (`DotaBusterDockWnd`, `42×118`): кликабельная боковая пилюля без `WS_EX_TRANSPARENT` и с `WM_MOUSEACTIVATE -> MA_NOACTIVATE` — при клике (HUD / Аудио / Доска) не забирает фокус у Dota 2.
- Поиск целевого окна: `target_viewport_rect()` ищет `FindWindowW("SDL_app", "Dota 2")` (видимое, не свёрнутое окно) или откатывается на разрешение основного экрана.

### 4.5. GUI, темы и кастомизация (`src/ui/mod.rs`, `src/ui/visuals.rs`)
- Вкладки `NavTab`: `Home`, `Meta`, `Draft`, `Overlay`, `Match`, `MyHeroes`, `Settings`, `Account`.
- 5 цветовых тем `AppTheme` (`CrimsonDark`, `MidnightBlue`, `EmeraldGrove`, `VoidAmethyst`, `ImmortalGold`): переключаются из шапки (`set_active_app_theme` + `apply_visual_style`), все карточки настроек (`pts_setting_card_frame`), бейджи иконок (`pts_setting_icon_badge`), кнопки ролей, превью миникарты/экрана и скроллбары используют `palette::*`.
- Кастомизация профиля (`account_profile.json` + `account_avatar.png`): загрузка PNG/JPEG фото (`image` с фичей `"jpeg"`), 10 рамок `AvatarFrame`, 9 значков `NickBadge` (часть в `assets/badges/`), 6 фонов `BannerBackground`.
- Для плавности бокового меню и кнопок используется helper `smooth_anim_t` на базе `unstable_dt` и `ctx.request_repaint()`. Важное правило для боковой панели: фон пунктов всегда рисуется **100% непрозрачным** (от `palette::sidebar_bg()` к активному цвету), а левая дуга `palette::crimson()` рисуется под сдвинутым вправо на `3.2 * t` передним слоем внутри выделенного прямоугольника кнопки.
- Все векторные иконки (`draw_setting_icon`, `draw_map_legend_icon`, `draw_telegram_icon`, `draw_minimap_showcase_card`, галочка `✓` в `draw_segmented_choices`) отрисовываются напрямую через `egui::Painter` без зависимости от юникодных символов системного шрифта.

---

## 5. Проверка, тестирование и сборка

```powershell
# Проверка без предупреждений
cargo check --offline --bin dotabuster

# Запуск 35 юнит-тестов (1 живой сетевой тест OpenDota отмечен #[ignore])
cargo test --offline

# Повторный запуск включая сетевой дымовой тест OpenDota
cargo test -- --ignored

# Релизная сборка
cargo build --offline --release
```

### Практические советы для агента при правках
1. **Не забудь остановить запущенный процесс перед заменой exe**: Windows не даст перезаписать `DotaBuster.exe`, если он запущен (`Stop-Process -Name "DotaBuster" -Force`).
2. **UI-контраст и кликабельность**: при добавлении элементов в `render_sidebar`, `pts_setting_row_reserved` или `draw_segmented_choices` сохраняйте фиксированные ширины/резервы (`right_reserve`), чтобы подписи не накладывались на элементы справа, а оверлей (`hwnd_toast` / `hwnd_board`) не терял флаг `WS_EX_TRANSPARENT`.
3. **Не ломайте ролевую политику**: правила для мида (отключение лотусов) и керри/саппортов (отключение мидовых рун) покрыты тестами в `src/coach/mod.rs` — обязательно прогоняйте `cargo test` после правок.
4. **Не пушьте напрямую в `main`**: работайте через отдельную ветку (`git checkout -b feature/...`) и Pull Request.
