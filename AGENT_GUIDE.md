# AGENT_GUIDE.md — Подробное руководство по архитектуре DotaBooster

Этот документ предназначен для разработчиков и AI-агентов, которые будут поддерживать, дорабатывать и тестировать проект **DotaBooster** (имя бинарника Crate: `dotabuster`, релизный файл: `DotaBooster.exe`).

---

## 1. Общая идея и технологический стек

**DotaBooster** — Windows-приложение на **Rust** (edition 2021), которое:
1. Принимает JSON-пакеты **Dota 2 Game State Integration (GSI)** по локальному HTTP.
2. Загружает статистику меты, контрпики, тайминги предметов (`/api/scenarios/itemTimings`), составы матчей (`/api/live`), популярные сборки и иконки из **OpenDota API** и **Steam CDN** с локальным дисковым кэшем.
3. Распознаёт героев в топбаре/драфте/таблице `Tab` и на миникарте без вмешательства в память игры с помощью **Windows.Graphics.Capture (D3D11 ROI)**, **Windows.Media.Ocr** и встроенного **183-портретного атласа**.
4. Рассчитывает таймеры карты, рекомендации по драфту (`fit_pct`), прокачке способностей, фланговому вардингу (`WardAdvisor`) и покупке предметов с тайниками под текущую роль и стадию матча.
5. Отображает главный интерфейс на **egui / eframe (`0.31`)** и **7** отдельных нативных **Win32 Layered Windows** (`WS_EX_LAYERED | WS_EX_TOPMOST`) поверх Dota 2 (включая интерактивный оверлей драфта и кликабельные панели управления/меню).

Основные зависимости ([Cargo.toml](Cargo.toml)):
- `eframe = "0.31"` (внутри `egui`) — GUI главного окна (`1300×800`) и мини-режима.
- `tiny_http = "0.12"` — встроенный HTTP POST-сервер для приёма GSI.
- `serde`, `serde_json` — разбор GSI JSON, индекса портретов и кэша OpenDota / пула героев.
- `image = "0.25"` (`png`, `jpeg`) — декодирование PNG-иконок/атласа и загрузка пользовательских аватаров (PNG/JPEG).
- `ab_glyph = "0.2"` — программная растеризация шрифтов (`Segoe UI` / `Segoe UI Bold`) прямо в BGRA-буфер Win32-оверлеев.
- `winreg = "0.56"`, `windows = "0.58"`, `windows-sys = "0.59"` — поиск Steam в реестре, WinRT/D3D11 захват `Windows.Graphics.Capture`, `WinHTTP`, layered-окна GDI/User32, мьютекс `SingleInstanceGuard` и глобальные хоткеи.

---

## 2. Карта файлов и модулей

```
src/
├── main.rs            # Точка входа, SingleInstanceGuard, иконка окна, шрифты Segoe UI, запуск GSI и eframe (DotaBoosterShell 1300x800)
├── auth/
│   └── mod.rs         # Авторизация/регистрация через WinHTTP (https://dotabooster.online), auth_session.json, рефералы, баг-репорты (CF_DIB/файлы) и автообновление GitHub Releases
├── gsi/
│   ├── mod.rs         # Экспорт server и types
│   ├── server.rs      # HTTP POST слушатель 127.0.0.1:47520, SharedGsiState, clock_anchor / synced_clock_now(), ответ 200 OK до дампа gsi_latest.json
│   └── types.rs       # GsiPayload, NormalizedGameState, received_at, stash_items, neutral_enhancement (7.38+) и парсинг фаз/слотов/драфта/миникарты
├── steam/
│   └── mod.rs         # Поиск Steam, libraryfolders.vdf, авто-обновление GSI cfg (buildings=0, couriers=0), видеорежим и DotaUserSettings
├── meta/
│   └── mod.rs         # OpenDota API (itemTimings, /api/live, Explorer таланты/talents_cache) + Steam CDN (WinHttp), 8-поточная предзагрузка, кэш
├── coach/
│   ├── mod.rs         # Роли, таймеры (лотусы < 900с, стак :55), RoleAlertPolicy, таланты (hero_talents.json), NotificationDispatch, HeroManaStatus, RoshanTracker, SkillAdvisor
│   ├── heroes.rs      # Встроенный каталог 128 героев Dota 2 (ALL_HEROES), роли, BuildStyle, алиасы поиска (ру/en/сленг/OCR)
│   ├── build.rs       # Стадийные сборки (Start/Early/Mid/Late + situational_items), hero_uses_bottle, hero_accepts_counter, тайминги OpenDota, 5v5 угрозы
│   ├── draft.rs       # Подбор героев в драфте (fit_pct, recommend_draft_overlay_picks), пул 15 героев на роль, контрпики, HeroPoolPrefs
│   └── wards.rs       # Умный ролевой вардинг (InProgress >= 55с, автосброс 30с / кулдаун 120с, is_strict_mid_spot, stash_items, existing_friendly_wards_uv)
├── vision/
│   ├── mod.rs         # CV-пайплайн: кэш 2-этапного ZNCC (PreparedMinimapTmpl), анти-телепорт фильтр, dead_topbar_enemies, release_wgc_session, Tab OCR и варды
│   ├── wgc.rs         # Аппаратный захват Dota 2 через WGC (D3D11 ROI, отказ Win10 border_blocked без жёлтой рамки, release_session)
│   └── ocr.rs         # Фоновый persistent-воркер Windows.Media.Ocr (en-US/ru) для распознавания таблицы по Tab
├── overlay/
│   └── mod.rs         # Отдельный поток Win32: 7 layered окон (HUD 720×102, Доска 1020×330, Сборка 72×74, Миникарта 56px, Меню 304px, Драфтер, SWP_NOOWNERZORDER + became_dota_fg)
├── audio/
│   └── mod.rs         # Офлайн-пакеты (Anime/Altushka, 38×2 WAV) + WSOLA + WinRT SpeechSynthesizer + фонетика 128 героев (:55/:53)
└── ui/
    ├── mod.rs         # DotaBoosterShell (1300×800), render_updating_screen, спиннер «Ожидание игры...», «Мои герои» с приоритетами, «Аккаунт» (рефералы) и «Нашел баг ?»
    └── visuals.rs     # AppTheme (5 палитр, Бургунди вместо Изумрудной), миникарта dota_minimap.png, draw_hero_card_tile, draw_centered_circle_badge, SidebarIcon
assets/
├── db_avatar.png / .ico / app.rc  # Брендовая иконка окна, .exe и Win32-оверлеев
├── dota_minimap.png               # Текстура реальной карты Dota 2 для интерактивной миникарты в UI
├── hero_talents.json              # Встроенная база талантов и способностей для всех 128 героев
├── portraits_atlas.png            # Встроенный атлас из 183 портретов героев (база + Arcana/Persona)
├── portraits_index.json           # Индекс ключей героев для атласа портретов
├── badges/                        # 6 PNG-значков у ника (badge_aa/axe/rapier/roshan/void/wk.png)
└── voice/
    ├── altushka/                  # 38 вшитых WAV-клипов Silero TTS (xenia, 24 kHz mono PCM, вкл. water_*_nobottle)
    └── anime/                     # 38 вшитых WAV-клипов Silero TTS (baya, 24 kHz mono PCM, вкл. water_*_nobottle)
site/                              # Веб-платформа (FastAPI + SQLite + Three.js + ЮKassa + Amvera)
├── app.py / amvera.yml / Procfile / requirements.txt / README.md
└── static/                        # index.html, checkout.html, admin.html, app.js, metrika-consent.js, scene.js, hero3d.js, audio/, showcase/
```

---

## 3. Потоковая модель и обмен данными

При запуске приложения работают **6 потоков / групп потоков**:

1. **Главный GUI-поток (`eframe`)** (`src/main.rs`, `src/ui/mod.rs`)
   - Отрисовывает фиксированное безрамочное окно `DotaBooster` (`1300×800`) или компактное мини-окно (`390×178`). Защита от дублирующего окна — `acquire_single_instance()`.
   - В `DotaBusterApp::update()` забирает снимок из `Arc<Mutex<LiveCoachCore>>`, синхронизирует пользовательские настройки (`role`, `overlay_toasts`, `overlay_scale_pct`, `overlay_opacity_pct`, `board_hotkey`, `voice_*`, и др.), передаёт `pending_actions` и вызывает `core.step()`.

2. **Поток GSI HTTP-сервера (`spawn_gsi_server`, `src/gsi/server.rs`)**
   - Слушает `127.0.0.1:47520` (`DEFAULT_GSI_PORT`), проверяет лимит тела (`2 МБ`) и токен `auth.token == "dotabuster_local_v1"`.
   - Преобразует `GsiPayload` в `NormalizedGameState::from_raw(...)`, периодически сбрасывает сырой пакет в `%LOCALAPPDATA%\DotaBuster\logs\gsi_latest.json` (`maybe_dump_gsi_latest`), будит коуча через `Condvar` и вызывает `ctx.request_repaint()`.

3. **Фоновый поток тренера (`spawn_coach_worker`, `src/ui/mod.rs`)**
   - Критически важен для работы в бою: **даже если главное окно свёрнуто или перекрыто Dota 2**, `spawn_coach_worker` ждёт `wait_for_packet_or_timeout(60ms)` и сам вызывает `core.step()`.
   - Внутри `LiveCoachCore::step()`:
     - Применяет 1:1 интерполяцию часов `synced_clock_now`, читает события горячих клавиш и кликов оверлея (вкл. `DraftToggleFavCard` для двустороннего обновления избранного) через `overlay.poll_hotkeys()`.
     - Вызывает `self.vision.update(...)`, `evaluate_match()`, `analyze_live_build()`, `dispatch_live_alerts()` (с умным контекстом врагов с панельки), `sync_in_game_hud()`, `sync_coach_board()`, `sync_build_window()`, `sync_minimap_overlay()`, `sync_menu_overlay()` и `sync_draft_overlay()`.

4. **Поток обновления метаданных + 8 воркеров иконок (`MetaService::new`, `src/meta/mod.rs`)**
   - Сразу при старте синхронно читает локальный JSON-кэш и предзагружает иконки/портреты в 8 потоков.
   - Фоном опрашивает OpenDota по HTTPS (`winhttp_get_bytes` -> `api.opendota.com`):
     - `/api/heroStats` (TTL 6ч), `/api/constants/items` (TTL 24ч), `/api/heroes/{id}/itemPopularity`, `/api/heroes/{id}/matchups`, `/api/scenarios/itemTimings?hero_id={id}` (TTL 12ч), плюс `/api/live` (`lookup_live_match_rosters`).
   - Качает и кэширует PNG из `cdn.cloudflare.steamstatic.com` в `%LOCALAPPDATA%\DotaBuster\cache\{items,heroes,models,abilities}`.

5. **Поток Win32-оверлея (`OverlayController::new`, `src/overlay/mod.rs`)**
   - Общается с UI/коучем через два канала `mpsc`: `OverlayCmd` (внутрь) и `HotkeyEvent` (наружу).
   - Управляет 7 popup layered-окнами (`DotaBoosterOverlayWnd`, `DotaBoosterBoardWnd`, `DotaBoosterDockWnd`, `DotaBoosterBuildWnd`, `DotaBoosterMinimapWnd`, `DotaBoosterMenuWnd`, `DotaBoosterDraftWnd`) и обрабатывает цикл Windows-сообщений (`PeekMessageW` + `WM_HOTKEY`).

6. **Поток аудио (`AudioEngine::new`, `src/audio/mod.rs`)**
   - Генерирует 3 чистых 16-bit PCM WAV-сигнала (`CueTone::{Info, Timing, Warning}`) и воспроизводит их через `winmm::PlaySoundW`.
   - Поддерживает 3 диктора `VoiceNarrator`: `Anime` (`baya`, 38 вшитых `24 kHz` WAV), `Altushka` (`xenia`, 38 вшитых `24 kHz` WAV) и `Gryaznulka` / динамические тактические фразы (скрытый фоновый `powershell` процесс с **WinRT `Windows.Media.SpeechSynthesis.SpeechSynthesizer`** `Microsoft Irina`/`Microsoft Pavel` и откатом на `System.Speech`, с фонетическим словарём всех 128 героев).
   - Встроенный тайм-стретч `time_stretch_wsola()` (Verhelst–Roelands WSOLA) меняет темп речи в диапазоне `50%–150%` без искажения высоты тона и фазы; выбранный `AudioMode` сохраняется в `VoicePrefsCfg.mode`, а сэмплы предпрослушивания запускаются неблокирующе через `play_wav_async()` с прерыванием `stop_wav_playback()`.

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
- Рендеринг выполнен вручную на CPU в `Canvas` (`BGRA` premultiplied alpha) через **GDI `CreateDIBSection` + `UpdateLayeredWindow`** с тематическими градиентными и стеклянными карточками с нулевой задержкой и 100% поддержкой прозрачности.
- **Неблокирующие окна (`WS_EX_TRANSPARENT`)**:
  1. `hwnd_toast` (`DotaBoosterOverlayWnd`, `720px` × высота контента): увеличенный тематический верхний HUD (`102px` с портретом `42×42`, полосами HP/MP, следующим слотом, 2 таймерами, статусом выкупа/Рошана, КДА, крипами), пилюля прокачки скилла (`468×40`) и тост (`476×68`); отступ сверху `68.0 * scale` очищает баннер «До горна».
  2. `hwnd_board` (`DotaBoosterBoardWnd`, `1020×330`): увеличенная двухкарточная «Доска тренера» (`Тильда (~)` / `Alt + X` / `F9`) — слева прокачка, талант, нейтралка и телеметрия, справа 5 строк угроз соперника.
  3. `hwnd_build` (`DotaBoosterBuildWnd`): увеличенная горизонтальная панель сборки над 6-слотовым инвентарём (`compute_build_window_layout`, слоты `72×74`, «По ситуации» `32px`) + полоса контр-слотов (`34px`) с иконками вражеских героев (`BuildCounterPin.hero_icon`).
  4. `hwnd_minimap` (`DotaBoosterMinimapWnd`): метки ролевых вардов, MIA-маркеры пропавших врагов (включая `__mm_*`) и увеличенная верхняя полоса присутствия врагов (`56px`, портреты `30px`, бейджи `10.6px`).
- **Кликабельные без захвата фокуса (`WM_MOUSEACTIVATE -> MA_NOACTIVATE`)**:
  5. `hwnd_dock` (`DotaBoosterDockWnd`): боковая пилюля быстрого управления (HUD / Звук / Доска).
  6. `hwnd_menu` (`DotaBoosterMenuWnd`, `304×54/132`): панель выбора роли поверх главного меню Dota 2 (скрывается в бою и во время `hwnd_draft`).
  7. `hwnd_draft` (`DotaBoosterDraftWnd`, `584×166`): интерактивный оверлей выбора героя (топ-5 рекомендаций с `fit_pct%`, кликабельное переключение роли `MenuSelectRole` и звёздочка избранного `DraftToggleFavCard`).

### 4.5. GUI, темы и кастомизация (`src/ui/mod.rs`, `src/ui/visuals.rs`)
- Вкладки `NavTab`: `Home`, `Meta`, `Draft`, `Overlay`, `Match`, `MyHeroes`, `Settings`, `Account`, `BugReport`. Боковое меню (`exact_width(248.0)`, кнопки высотой `45.0` через `sidebar_nav_pill`) оснащено векторными иконками `SidebarIcon` + `draw_account_icon`.
- 5 цветовых тем `AppTheme` (`CrimsonDark`, `MidnightBlue`, `Burgundy`, `VoidAmethyst`, `ImmortalGold`): переключаются из шапки (`set_active_app_theme` + `apply_visual_style`), все элементы используют палитру `palette::*`.
- Карточки героев `draw_hero_card_tile` используют процедурные SDF-градиенты (`sdf_grid_mesh`, `hero_card_backdrop_mesh`, `hero_card_name_fade_mesh`) и поддерживают круговые бейджи приоритета `#N` из «Мои герои». Кастомизация профиля (`account_profile.json` + `account_avatar.png`): PNG/JPEG фото, 10 рамок `AvatarFrame`, 9 значков `NickBadge`, 6 фонов `BannerBackground`.

### 4.6. Компьютерное зрение (`src/vision/mod.rs`, `wgc.rs`, `ocr.rs`)
- Захват кадров через `Windows.Graphics.Capture` (`capture_dota_wgc_roi`, D3D11 + `CopySubresourceRegion` с `D3D11_BOX`) с откатом на `PrintWindow` / `BitBlt`.
- Встроенный атлас `assets/portraits_atlas.png` (`183` слота база + Arcana/Persona), калиброванная геометрия `1920×1080` топбара, фильтр обесцвеченных мёртвых портретов по верхней 60% полосе, глобальная 10-слотовая уникальность, фоновый Tab OCR (`Windows.Media.Ocr`) и разбор `console.log`.

### 4.7. Авторизация, подписки и автообновление (`src/auth/mod.rs`)
- Работает напрямую с `DEFAULT_AUTH_URL = "https://dotabooster.online"` (либо с локальным сервером через переменную среды `DOTABOOSTER_AUTH_URL`) по `WinHTTP`.
- После входа токен сессии сохраняется в `%LOCALAPPDATA%\DotaBuster\auth_session.json` (`save_saved_auth_session` / `load_saved_auth_session`), благодаря чему повторный запуск автоматически проверяет `/api/session` без ввода пароля (при выходе вызывается `/api/logout` и файл удаляется).
- Модель `SubscriptionInfo` определяет тариф `Базовый` vs `DotaBooster Pro` и число оставшихся дней (`days_left`), синхронизируя видимость кнопки `Купить подписку` в шапке и карточку подписки в «Аккаунте».
- При старте фоном опрашивается `GITHUB_RELEASES_API` (`X2X13211/DotaBooster_Releases`); при выходе более новой версии (`is_newer_version`) в шапке появляется зелёная плашка `Обновить v...` для скачивания и перезапуска через `spawn_install_release_update`.

### 4.8. Веб-платформа и приём платежей (`site/`)
- Подробно описана в [`site/README.md`](site/README.md).
- Сервер на **FastAPI + SQLite3 (`DB_PATH`)** обслуживает авторизацию десктопного клиента, витрину на **Three.js** (`hero3d.js` / `scene.js`), оплату подписки Pro через **ЮKassa API v3** (`/checkout`), админку `/cp-7x2` и редирект скачивания последнего релиза из `X2X13211/DotaBooster_Releases`.
- `static/metrika-consent.js` отображает плавающее уведомление о cookie строго до запуска счётчика Яндекс Метрики (`init` вызывается только после подтверждения пользователя).

---

## 5. Проверка, тестирование и сборка

```powershell
# Проверка без предупреждений
cargo check --offline --bin dotabuster

# Запуск 70 юнит-тестов (1 живой сетевой тест OpenDota отмечен #[ignore])
cargo test --offline --release --bin dotabuster

# Повторный запуск включая сетевой дымовой тест OpenDota
cargo test -- --ignored

# Релизная сборка
cargo build --offline --release
```

### Практические советы для агента при правках
1. **Не забудь остановить запущенный процесс перед заменой exe**: Windows не даст перезаписать `DotaBooster.exe`, если он запущен (`Stop-Process -Name "DotaBooster" -Force`).
2. **UI-контраст и кликабельность**: при добавлении элементов в `render_sidebar`, `pts_setting_row_reserved` или `draw_segmented_choices` сохраняйте фиксированные ширины/резервы (`right_reserve`), чтобы подписи не накладывались на элементы справа, а оверлей (`hwnd_toast` / `hwnd_board` / `hwnd_build`) сохранял `WS_EX_TRANSPARENT`.
3. **Не ломайте ролевую политику**: правила для мида (отключение лотусов) и керри/саппортов (отключение мидовых рун) покрыты тестами в `src/coach/mod.rs` — обязательно прогоняйте `cargo test` после правок.
4. **Не пушьте напрямую в `main`**: ветка `main` защищена Repository Ruleset (обязателен Pull Request); работайте в `develop_branch_2` или отдельной ветке и открывайте PR в `main`.
