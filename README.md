# DotaBooster

Настольный компаньон для **Dota 2** на Rust (Windows) с интеграцией через **Game State Integration (GSI)**, живой аналитикой сборки и драфта на базе OpenDota API и прозрачным Win32-оверлеем поверх игры.

## Основные возможности

- **Локальный GSI-сервер (`127.0.0.1:47520`)**: получает состояние матча, драфта, способностей, инвентаря, событий, миникарты (`minimap_objects`, `spectator_heroes`) и Рошана в реальном времени без внедрения в память игры; сбрасывает последний сырой пакет в `%LOCALAPPDATA%\DotaBuster\logs\gsi_latest.json`.
- **Автонастройка Steam / Dota 2**: находит библиотеку Steam через реестр Windows и `libraryfolders.vdf`, создаёт и автоматически обновляет устаревший `gamestate_integration_dotabuster.cfg` (`buffer 0.0`, `throttle 0.1`), проверяет флаг `-gamestateintegration`, видеорежим и подхватывает пользовательские настройки миникарты из `user_convars.vcfg` (`DotaUserSettings`).
- **Аппаратный захват и распознавание (`Windows.Graphics.Capture` + Tab OCR + 183 портрета)**: быстрый GPU ROI-захват топбара/миникарты (`wgc.rs`), нативный фоновый `Windows.Media.Ocr` для таблицы `Tab` (`ocr.rs`), встроенный атлас `183` портретов Arcana/Persona, детектор вражеских вардов, трекинг пропавших героев и `__mm_*` маркеров последней позиции.
- **Мета и живые сборки (OpenDota + Steam CDN)**: подгружает статистику героев, популярные сборки, средние тайминги предметов (`/api/scenarios/itemTimings`), составы матчей (`/api/live`), контрпики и кэширует JSON и PNG-иконки локально в `%LOCALAPPDATA%\DotaBuster\cache`.
- **Ролевые таймеры, сборки и алерты**: отслеживает руны (воды 2:00/4:00, усиления 6:00+, мудрости 7:00+, богатства), лотосы (автоотключение лотосов на миде и мидовых рун для саппортов/керри), Терзателя, Рошана/Аегис, стаки, ролевой вардинг (`WardAdvisor`), покупку/нехватку выкупа (`До горна`, `Выкуп ОК`, `Выкуп КД`), отсутствие TP, нехватку BKB, ситуативные предметы для всех 128 героев и приоритеты кражи/морфа (`Rubick` / `Morphling`).
- **Win32-оверлей поверх окна Dota 2** (`Окно без рамки` / `В окне`):
  - Прозрачные не-блокирующие уведомления (`WS_EX_LAYERED | WS_EX_TRANSPARENT`) и увеличенный тематический верхний HUD (`720×102`) с портретом героя (`42×42`), полосами HP/MP, следующим предметом, ролью, уровнем, КДА, золотом, таймерами и пилюлей прокачки (`468×40`) с настраиваемым размером (`50%–150%`) и прозрачностью (`25%–100%`), очищенный от наложения с баннером «До горна».
  - Увеличенная горизонтальная панель сборки прямо над инвентарём (`compute_build_window_layout`, карточки `72×74`, «По ситуации» `32px`) с иконками врагов на контр-слотах (`34px`), интерактивный оверлей драфта (`hwnd_draft` с топ-5 рекомендациями и переключением избранных), увеличенная полоса присутствия врагов и маркеры миникарты (`hwnd_minimap`, `56px` / `30px` портреты), меню выбора роли в главном меню игры (`hwnd_menu`), а также двухкарточная **Доска тренера** (`1020×330`) по горячей клавише (`Тильда (~)` / `Alt + X` / `F9`) и боковая мини-панель управления (`hwnd_dock`).
- **Голосовые подсказки и звуковые сигналы**: синтезированные WAV-сигналы (`winmm::PlaySoundW`), два встроенных офлайн-пакета озвучки (по **38** клипов `24 kHz` WAV через Silero TTS — **«Аниме»** и **«Альтушка»**, включая отдельные клипы для рун воды без Bottle) и динамическая русская озвучка через **WinRT `SpeechSynthesizer`** (с откатом на `System.Speech`: `Microsoft Irina` и `Microsoft Pavel` / **«Грязнулька»**) с фонетикой всех 128 героев, WSOLA-растяжением речи по скорости (`50%–150%`), настройкой громкости и мгновенным предпрослушиванием.
- **Темы оформления и кастомизация профиля**: 5 встроенных цветовых тем (**Багряная**, **Полночь**, **Бургунди**, **Пустота**, **Золото**), вкладка «Аккаунт» с загрузкой своего фото аватара (PNG/JPEG), выбором 10 анимированных рамок, 9 значков у ника и 6 фонов баннера.
- **Персональный пул героев и одиночный запуск**: экран «Мои герои» сохраняет избранных/исключённых героев в `%LOCALAPPDATA%\DotaBuster\hero_pool.json`; встроенный `SingleInstanceGuard` защищает от дублирующего запуска приложения.

---

## История изменений релиза (UI + бэкенд)

### 1. Ребрендинг и иконки `DotaBooster`
- Приложение переименовано в **DotaBooster** (`src/main.rs`, `src/ui/mod.rs`, `src/coach/mod.rs`, `src/meta/mod.rs`, `src/steam/mod.rs`, `src/overlay/mod.rs`).
- Добавлен логотип `DB` (`assets/db_avatar.png`, `assets/db_avatar.ico`, `assets/app.rc`, `build.rs`):
  - Встроен как ресурс исполняемого файла `.exe` для Windows при сборке через `rc.exe` в `build.rs`.
  - Устанавливается окну приложения (`ViewportBuilder::with_icon`) в `src/main.rs`, заменяя стандартную иконку `eframe` на панели задач.
  - Интегрирован во все 3 окна Win32-оверлея (`DotaBoosterOverlayWnd`, `DotaBoosterDockWnd`, `DotaBoosterBoardWnd`) с билинейным сглаживанием (`Canvas::blit_icon_rounded`).

### 2. Окно приложения и верхняя панель (`src/main.rs`, `src/ui/mod.rs`, `src/ui/visuals.rs`)
- Размер окна зафиксирован на **`1300×800`** без системной рамки и кнопки разворачивания (`with_decorations(false)`, `with_resizable(false)`, `with_maximize_button(false)`).
- В верхней панели убраны декоративные элементы (красный ромб слева и снежинка справа), заголовок `DotaBooster v0.3` сдвинут к левому краю; добавлены обновлённые капсулы статуса (`header_capsule_pill`) и кнопки управления окном (`header_window_ctrl_button`).

### 3. Вкладка «Главная» (`render_home_tab`) и пул героев (`src/coach/draft.rs`)
- Блок `ГЕРОИ НА <РОЛЬ>` расширен до **10 героев на каждую роль** (2 ряда по 5 карточек); в `HERO_POOL` добавлены `Slark`, `Invoker`, `Zeus`, `Lina`, `Underlord`, `Doom`, `Tusk`, `Nyx Assassin`, `Tiny`, `Bounty Hunter`, `Mirana`, `Warlock`, `Witch Doctor`, `Disruptor`, `Shadow Shaman`, `Lich`.
- Высота карточек героев в `draw_hero_pool_tile` унифицирована через `HERO_POOL_TILE_H = 175.0`.
- Блок `ТОП МЕТЫ` выводит **20 метовых героев** (`#1`–`#20`) с выровненным столбцом рангов (`28px`), иконками и процентом побед.
- Из верхнего баннера удалены тестовые кнопки (`Тестовый матч`, `Тест драфта`), убрана лишняя пустая область внутри карточки `ПОДКЛЮЧЕНИЕ И СИСТЕМА`.

### 4. Вкладка «Оверлей в игре» (`render_overlay_tab`)
- Карточки настроек (`Подсказки / Размер / Видимость / Клавиша`, `Командный тренер`, `Сборка над инвентарём / Подсказка по нейтралкам`) перенесены в левую колонку напротив блока `УВЕДОМЛЕНИЯ О СОБЫТИЯХ` справа.
- Блок превью (`КАК ВЫГЛЯДИТ УВЕДОМЛЕНИЕ В ИГРЕ` и `ПОЗИЦИЯ НА ЭКРАНЕ DOTA 2`) растянут снизу на всю ширину окна; заголовки и интерактивные превью-блоки отцентрированы по горизонтали (`draw_toast_preview_card`, `draw_screen_preview`).
- Удалён блок `ТЕСТОВЫЕ УВЕДОМЛЕНИЯ ПРЯМО СЕЙЧАС`.

### 5. Вкладка «Матч и таймеры» (`render_match_tab`, `src/meta/mod.rs`)
- В режиме ожидания матча верхний баннер `Сейчас матч не запущен` растянут на всю ширину вкладки; удалены подпись `РАДАР МАТЧА И СБОРКА` и блок `ПОДГОТОВКА К СБОРКЕ`.
- В `ШПАРГАЛКА ТАЙМИНГОВ КАРТЫ` подключены реальные иконки рун и объектов карты с Steam CDN (`bottle_bounty`, `bottle_water`, `famango`, `bottle_doubledamage`, `tome_of_knowledge`, `aghanims_shard`, `aegis`) и предзагрузкой в `prewarm_overlay_icons`.
- Удалена кнопка `Показать тост в игре` из блока `ВСПЛЫВАЮЩИЕ УВЕДОМЛЕНИЯ В МАТЧЕ`.

### 6. Полосы прокрутки и очистка интерфейса (`Мета`, `Драфт`, `Мои герои`, `Настройки`)
- Отключён плавающий скролл (`style.spacing.scroll.floating = false`, `bar_width = 5.0`, `bar_inner_margin = 8.0`) и добавлен `card_frame_scroll()`, чтобы полосы прокрутки располагались у правого края контейнеров без наложения на строки, проценты и чипы героев (`meta_hero_scroll`, `draft_hero_picker_scroll`, `draft_rec_scroll`).
- Переключатели поведения окна/звука (`Тихо`, `Поверх`, `Мини-окно`) вынесены во вкладку «Настройки» с векторными иконками (`SettingIcon::VolumeOff`, `Pin`, `MiniWindow`); убран блок `АВТОМАТИКА В ИГРЕ И ГОРЯЧИЕ КЛАВИШИ`.
- На вкладке «Мои герои» удалена текстовая строка счётчика `Выбрано X из 128...`.

### 7. Бэкенд, компьютерное зрение и внутриигровые оверлеи (перенесены из `develop_branch_1`)
- **Компьютерное зрение (`src/vision/mod.rs`)**: захват клиентской области Dota 2 (`GetClientRect` + `ClientToScreen`), распознавание героев в топбаре, таргете, таблице счёта и на миникарте, трекинг пропавших с карты врагов и детектор вражеских вардов с фильтрацией статических построек и баз.
- **Ролевой вардинг (`src/coach/wards.rs`)**: советы `WardAdvisor` по покупке и установке Observer/Sentry Ward для мидера и саппортов с учётом зарядов `item_ward_dispenser` (`secondary_charges`) и автоочисткой после установки.
- **Сборки на 128 героев и экономика старта (`src/coach/build.rs`)**: разделение стартового пака `<= 600` золота и основной сборки после появления на фонтане, советы по остатку стартового золота, ориентировочные тайминги слотов и отдельный слой 5v5 контр-предметов (`counter_advices`).
- **Озвучка и последовательные оверлеи (`src/audio/mod.rs`, `src/overlay/mod.rs`)**: диктор `VoiceNarrator::Anime` и русские `ru-RU` голоса, очередь уведомлений `toast_queue` без наложения звуков, горизонтальное окно сборки `hwnd_build`, миникарта с полосой присутствия врагов `hwnd_minimap` и интерактивная панель выбора роли в главном меню Dota 2 `hwnd_menu`.
- **Интеграция 5v5 (`src/ui/mod.rs`, `src/meta/mod.rs`, `src/gsi/types.rs`)**: объединение автодетекта CV, пакетов GSI (`minimap_objects`, `spectator_heroes`) и ручного выбора героев в драфте + 8 потоков предзагрузки портретов и иконок миникарты.

### 8. Дизайн приложения, цветовые темы, аккаунт и сборки
- **5 цветовых тем и единая палитра (`src/ui/visuals.rs`, `src/ui/mod.rs`)**:
  - Добавлены темы `AppTheme` (`Багряная`, `Полночь`, `Изумруд`, `Пустота`, `Золото`) в таблице `THEMES` (`ThemePalette`) с переключателем в шапке и обновлением стилей `egui` через `apply_visual_style()`.
  - Переведены на токены `palette::*` карточки настроек (`pts_setting_card_frame`), бейджи иконок (`pts_setting_icon_badge`), кнопки ролей на Главной и в «Мои герои», подложки `draw_minimap_showcase_card()` и `draw_screen_preview()`, а также убрана фоновая плашка у кнопок `-` и `X` (`header_window_ctrl_button`).
- **Вкладка «Аккаунт» и загрузка фото (`src/ui/mod.rs`, `src/ui/visuals.rs`, `assets/badges/`, `Cargo.toml`, `Cargo.lock`)**:
  - Реализованы кастомные анимированные рамки аватара (`AvatarFrame`, 10 вариантов в 2 ряда), значки у ника (`NickBadge`, 9 вариантов с `assets/badges/badge_*.png`), фоны баннера (`BannerBackground`, 6 вариантов) и сохранение профиля в `%LOCALAPPDATA%\DotaBuster\account_profile.json` (`AccountProfileCfg`).
  - Добавлена загрузка собственного фото профиля (`spawn_avatar_file_picker` -> `%LOCALAPPDATA%\DotaBuster\account_avatar.png`); в `Cargo.toml` для крейта `image` включена поддержка `jpeg` (обновлён `Cargo.lock`).
- **Выравнивание вкладок и «Ситуативные предметы» (`src/ui/mod.rs`, `src/ui/visuals.rs`, `src/coach/draft.rs`, `src/coach/build.rs`)**:
  - В `src/coach/draft.rs` пул `HERO_POOL` расширен до **15 героев на каждую из 5 ролей** (`role_pool_heroes`), `HERO_POOL_TILE_H` настроена на `150.0` (сетка `5×3` на Главной без внешнего скроллбара), колонки Главной и «Мета и сборки» выровнены по нижней границе окна.
  - В `src/coach/build.rs` (`RoleBuildStages::situational_items`, `resolve_situational_items()`, `hero_situational_signature()`, `style_situational_fallback()`) добавлены ситуативные предметы для всех 128 героев с фильтрацией дублей и сырых компонентов, отображаемые под «Поздней игрой» во вкладке «Мета и сборки».

### 9. Озвучка, офлайн-пакеты и WSOLA (`src/audio/mod.rs`, `assets/voice/`)
- **Офлайн-озвучка без облачных API и ключей**: удалена логика Gemini API; работают три диктора `VoiceNarrator` — `Gryaznulka` (`System.Speech` TTS), `Altushka` (`Silero TTS xenia`) и `Anime` (`Silero TTS baya`), настройки сохраняются в `%LOCALAPPDATA%\DotaBuster\voice_config.json` (`VoicePrefsCfg`).
- **Встроенные клипы (`assets/voice/altushka/`, `assets/voice/anime/`)**: по **36 WAV-файлов** (`24 kHz`, 16-bit mono PCM, enum `VoiceClipKind`) вшиваются прямо в бинарник через макрос `define_voice_pack!`; клипы `altushka` перемастерены с чистой естественной интонацией без агрессивной фильтрации и искусственного сленга.
- **Качественный тайм-стретч и живое предпрослушивание**: `time_stretch_wsola()` переведён на классический Verhelst–Roelands (1993) WSOLA без металлических искажений на нестандартной скорости (`50%–150%`), добавлено прерываемое асинхронное проигрывание `play_wav_async()` / `stop_wav_playback()` и автоматический перезапуск примера в `src/ui/mod.rs` (`voice_preview_due`) при движении ползунков `Скорость` и `Громкость`.

### 10. Доработка навигации, карточек героев и слияние игровых механик из `develop_branch_1`
- **Боковое меню, шапка и карточки героев (`src/ui/mod.rs`, `src/ui/visuals.rs`)**:
  - Добавлены векторные иконки `SidebarIcon` для всех 7 вкладок левого меню (`Home`, `Meta`, `Draft`, `Overlay`, `Match`, `MyHeroes`, `Settings`) и обновлена иконка `draw_account_icon`.
  - Кнопки навигации и «Аккаунт» увеличены на 25% (`36 -> 45 px` через единый хелпер `sidebar_nav_pill`, ширина панели `248 px`), с капсулы `Бесплатный доступ` в шапке удалён боковой стикер скрещённых мечей.
  - Фоны карточек героев в `draw_hero_pool_tile` заменены на процедурные SDF-градиенты (`sdf_grid_mesh`, `hero_card_backdrop_mesh`, `hero_card_name_fade_mesh`) с подсветкой по атрибуту, диагональным световым лучом, тонким орбитальным ореолом и плавным нижним затуханием.
- **Игровые механики из `develop_branch_1` (коммит `60077b2`)**:
  - `src/vision/wgc.rs`, `src/vision/ocr.rs`, `src/vision/mod.rs`, `assets/portraits_atlas.png`, `assets/portraits_index.json`, `Cargo.toml`, `Cargo.lock`: WGC D3D11 ROI-захват, фоновый Tab WinRT OCR (`Windows.Media.Ocr`), встроенный 183-портретный атлас Arcana/Persona, 1080p-калибровка топбара, фильтр мёртвых слотов, `__mm_*` треки пропавших врагов, возврат табло (`confirmed_minimap_strip`, `confirmed_missing_markers`) и разбор `console.log`.
  - `src/steam/mod.rs`, `src/gsi/server.rs`, `src/main.rs`: авточтение настроек миникарты `DotaUserSettings` из `user_convars.vcfg`, авто-обновление устаревшего `gamestate_integration_dotabuster.cfg`, дамп `gsi_latest.json` и мьютекс одиночного запуска `SingleInstanceGuard`.
  - `src/meta/mod.rs`, `src/coach/build.rs`, `src/coach/mod.rs`, `src/coach/heroes.rs`: загрузка `/api/scenarios/itemTimings` и `/api/live`, сортировка OpenDota по таймингам (`sort_od_items_by_timing`, `item_progression_order_rank`), исправление `sanitize_progression`, приоритеты кражи/морфа (`Rubick` / `Morphling`), выкуп (`До горна`, `Выкуп ОК · {cost}з`), алиас `Bex & Bogg` (с сохранением блока ситуативных предметов).
  - `src/overlay/mod.rs`, `src/ui/mod.rs`: позиционирование панели сборки над инвентарём (`compute_build_window_layout`), иконка вражеского героя на контр-слотах (`BuildCounterPin.hero_icon`), кроп портретов без искажения пропорций (`blit_icon_rounded_styled`), отступ верхнего HUD ниже баннера «До горна» (`68.0 * scale`) и показ меню выбора роли по живому GSI (`gsi_live`).

### 11. Авторизация, автообновление, подписки и доработка UI (`src/auth/mod.rs`, `src/main.rs`, `src/ui/mod.rs`, `src/ui/visuals.rs`, `v0.3.2`)
- **Экран входа и регистрации (`src/auth/mod.rs`, `src/main.rs`, `src/ui/mod.rs`)**:
  - Стартовая оболочка переведена на `DotaBoosterShell` (`LOGIN_WIN_W = 1300.0`, `LOGIN_WIN_H = 800.0`) в `src/main.rs` (`mod auth`).
  - Реализованы встроенный экран входа и регистрации без обводки карточки (`AuthScreenMode::{Login, Register}`, `LoginState`, `render_login_window`), верхнее уведомление об ошибках/статусе (`render_login_top_toast`), кнопка показа/скрытия пароля (`draw_eye_icon` в `src/ui/visuals.rs`) и плавные кнопки переключения (`← Назад` / `Регистрация`).
  - Авторизация работает по HTTPS (`DEFAULT_AUTH_URL = "https://dotabooster.online"`, переопределяется `DOTABOOSTER_AUTH_URL`) через `WinHTTP`; токен сохраняется локально в `%LOCALAPPDATA%\DotaBuster\auth_session.json` (`save_saved_auth_session` / `load_saved_auth_session`) для автоматического входа без повторного ввода пароля.
- **Подписки, автообновление и полировка вкладок (`src/ui/mod.rs`, `src/ui/visuals.rs`, `src/auth/mod.rs`)**:
  - В шапке добавлены кнопка `Купить подписку` (`header_buy_sub_button`, скрывается при активной Pro-подписке) и плашка автообновления из `X2X13211/DotaBooster_Releases` (`spawn_install_release_update`); добавлен `AppTheme::slug()` для синхронизации темы с сайтом (`subscriptions_url_for_user`).
  - На Главной карточке тарифного баннера текст `Покупай подписку и выигрывай!` дополнен кнопкой `Оформить Pro →` непосредственно рядом с `от 199 ₽ / мес`.
  - Во вкладке «Аккаунт» добавлены кнопка `Выйти` без заливки справа от заголовка, карточка статуса `Подписка - Базовая` / `Подписка - Pro` с подсчётом оставшихся дней (`format_days_ru`), а блок `Оформление профиля` выровнен по высоте (`28.0` / `Margin::symmetric(18, 13)`) с карточкой подписки.

### 12. Синхронизация функционала из `develop_branch_1` (коммит `83b5c57`) с визуалом и авторизацией `develop_branch_2`
- **1:1 синхронизация часов и тайник (`src/gsi/server.rs`, `src/gsi/types.rs`)**: добавлены `clock_anchor` / `update_clock_anchor()` / `synced_clock_now()`, метка приёма `received_at` и чтение слотов тайника (`stash_items` учитывается в `has_item_containing` и при покупке вардов).
- **Быстрый CV и синхронизация панельки врагов (`src/vision/wgc.rs`, `src/vision/mod.rs`)**: проверка живости ROI-сессии `is_session_healthy`, 2-этапный ZNCC (`PreparedMinimapTmpl`), анти-телепорт фильтр (`accept_minimap_sighting_with_jump_guard`), очистка MIA мёртвых врагов (`dead_topbar_enemies`), 1-секундное обновление `confirmed_minimap_strip` и прямая выгрузка статуса панельки для алертов (`TrackedEnemySnapshot`, `tracked_enemy_snapshots_from_strip`, `visible_enemy_cluster_uvs`).
- **Внутриигровой драфтер, стартовые паки и фильтр сборок (`src/coach/draft.rs`, `src/coach/build.rs`)**:
  - `DraftRecommendation::fit_pct` (`score_to_fit_pct`), `offline_meta_role_bonus`, функция `recommend_draft_overlay_picks` (минимум 5 героев и топ-5 меты при скрытых пиках в Bots/Turbo).
  - Стартовые закупы на базе `sig_start` по архетипам/ролям (замена `ward_dispenser` на `ward_sentry`, резерв под Bottle темпо-мидерам, узкий фильтр `Magic Stick` против спамеров линии), `hero_uses_bottle` и `hero_accepts_counter` при сохранении `situational_items` на 128 героев.
- **Умный вардинг и тактические уведомления (`src/coach/wards.rs`, `src/coach/mod.rs`)**:
  - Проверка `stash_items` и союзных вардов (`existing_friendly_wards_uv`), строгие границы мида `is_strict_mid_spot`, фланговый анализ `evaluate_with_smart_context` (лимит 16:00 без варда).
  - Однократный триггер низкого HP (`low_hp_warned` / `press_bkb_warned`), расчёт кастов `Q` (`HeroManaStatus`, `evaluate_hero_mana_status` + мана-реген) и `collect_tactical_vision_alerts` (ганг на мид под руну строго `< 360` сек, вход вражеского саппорта в лес/тройку, смок-окно для саппортов).
- **Тематический HUD, оверлей драфта, WinRT TTS и веб-платформа (`src/overlay/mod.rs`, `src/ui/visuals.rs`, `src/ui/mod.rs`, `src/audio/mod.rs`, `assets/voice/*`, `site/`)**:
  - Верхний HUD `548×68` с `AppTheme`-капсулой, портретом, полосами HP/MP, `Q ×N` и следующим предметом; интерактивное окно драфта `hwnd_draft` (`DraftOverlayData`, `DraftToggleFavCard`, `MenuSelectRole`), `draw_toast_preview_card` под `palette::*`, синхронизация темы оверлея.
  - Расширены офлайн-паки до 38×2 WAV (`water_{soon,spawn}_nobottle.wav`), динамические фразы с именами всех 128 героев и числом выстрелов направлены на WinRT `SpeechSynthesizer` (`Microsoft Irina` / `Pavel`, откат на `System.Speech`) с сохранением `AudioMode` в `VoicePrefsCfg.mode`.
  - Сохранены целиком `DotaBoosterShell` (`1300×800`), `src/auth/mod.rs` (`dotabooster.online`), автообновление, оформление вкладок Главная и Аккаунт, темы и профильные рамки/значки.
  - В каталог [`site/`](site/README.md) вынесена автономная веб-платформа (`FastAPI` + `Three.js` 3D + `ЮKassa API v3` + админ-панель `/cp-7x2`), подключён баннер согласия на cookie с отложенной инициализацией Яндекс Метрики (`static/metrika-consent.js`) и обновлены тексты уведомления и окна «Персональные данные» (`static/app.js`).

### 13. Функциональные и UI-обновления v0.3.4 (таланты, 7.38+ нейтралки, рефералы, баг-репорты, WGC и интерфейс)
- **Рекомендации талантов и OpenDota Explorer (`src/coach/mod.rs`, `src/meta/mod.rs`, `assets/hero_talents.json`, `src/overlay/mod.rs`)**:
  - Добавлена база талантов `assets/hero_talents.json` для всех 128 героев (`HeroTalentData`, `TalentTier`, `TalentRecommendation`, `hero_talent_recommendation`, `suggest_skill_from_db`, `ability_max_allowed_rank`).
  - Реализована фоновая загрузка статистики талантов из OpenDota Explorer API (`ensure_hero_talent_winrates`, `register_live_talent_stats`) с кэшированием в `%LOCALAPPDATA%\DotaBooster\talents_cache\hero_<id>.json`.
  - Расширена пилюля прокачки на оверлее (`pill_w = 436px`) и добавлен блок таланта в **Доске тренера** (`CoachBoardData.talent_title` / `talent_detail`, размер доски `940×344`).
- **Нейтральные слоты патча 7.38+ и оптимизация GSI (`src/gsi/types.rs`, `src/gsi/server.rs`, `src/steam/mod.rs`)**:
  - В `NormalizedGameState` (`extract_items`) нейтральное чарование (`neutral_enhancement` — `neutral1` / `item_enhancement_*`) отделено от нейтрального артефакта (`neutral_item`).
  - В `spawn_gsi_server` HTTP `200 OK` отдаётся сразу до записи дампа `maybe_dump_gsi_latest`; в `build_gsi_cfg_content` отключены тяжёлые секции `buildings "0"` и `couriers "0"` с автообновлением устаревшего `.cfg`.
- **WGC без жёлтой рамки Windows 10 и стабильность оверлея (`src/vision/wgc.rs`, `src/vision/mod.rs`, `src/overlay/mod.rs`)**:
  - Добавлена строгая проверка `SetIsBorderRequired(false)` + `!IsBorderRequired()`: на Windows 10 (`< Build 22000`) WGC-сессия отклоняется (`border_blocked`) с автоматическим использованием `PrintWindow` / `BitBlt` без жёлтой рамки вокруг окна Dota 2; добавлен `release_session()` / `release_wgc_session()`.
  - Во все вызовы `SetWindowPos` Win32-оверлеев добавлены `SWP_NOOWNERZORDER` и триггер `became_dota_fg` для мгновенного восстановления слоя `HWND_TOPMOST` при возврате в Dota 2.
- **Уточнённый коучинг, вардинг и озвучка (`src/coach/mod.rs`, `src/coach/wards.rs`, `src/coach/build.rs`, `src/audio/mod.rs`)**:
  - Лотусы ограничены до 15-й минуты (`clock < 900`), добавлено уведомление первого стака (`Первый стак — ударь на :55`), доработана логика `smoke_gank_window` (от 3 врагов в группе и изолированный кор), а описания угроз на доске (`build_board_threat_cards_for_matchup`) сделаны яснее и короче.
  - `WardAdvisor`: старт подсказок в фазе `InProgress` (`clock >= 55`), авто-истечение активной точки (30 с) и кулдаун (120 с), исключение точек рядом с уже установленными союзными Observer/Sentry вардами (`existing_friendly_wards_uv`).
  - В `audio/mod.rs` добавлена фонетика `:55` и `:53`, а фраза первого стака вынесена в динамический TTS для точного произношения времени.
- **Реферальная программа, тикеты поддержки и чистка интерфейса (`src/auth/mod.rs`, `src/ui/mod.rs`, `src/ui/visuals.rs`, `assets/dota_minimap.png`)**:
  - Во вкладке **«Аккаунт»** реализована генерация постоянной HMAC-подписанной ссылки аккаунта (`spawn_generate_referral` -> `?tab=pricing&ref=<login>-<hash>`, бонус **+10 дней Pro** после первой оплаты друга), текст карточки отцентрирован (`centered_wrapped_text`).
  - Добавлена вкладка **«Нашел баг ?»** под «Настройками»: форма тикетов поддержки (`BUG_REPORT_CATEGORIES`), прикрепление до 4 скриншотов из файла или буфера обмена (`spawn_prepare_bug_screenshot`, `spawn_prepare_clipboard_bug_screenshot` с автоматическим сжатием), список **«Мои обращения»** со статусами из админки и кнопкой Telegram `https://t.me/dota_booster`.
  - Миникарта в приложении переведена на реальную карту (`assets/dota_minimap.png`) в единой стилистике с сайтом и иконками вражеских вардов с красной обводкой; во вкладке «Матч» убраны лишние карточки и баннер в пользу центрированного анимированного спиннера `Ожидание игры...`, а в «Драфте», «Мета и сборки» и «Мои обращения» удалены лишние тестовые/ручные кнопки.
- **Веб-платформа и защита платежей (`site/`)**:
  - Добавлены реферальные эндпоинты `/api/referral/generate` и `/api/referral/resolve`, верхнее вылетающее уведомление `Приглашение от <user>` (`.site-toast` / `.checkout-status.ref`) и жёсткая серверная и клиентская блокировка самореферала (`_is_self_referral_attempt`, проверка логина, регистра, пробелов, `email_norm` и `receipt_email` на `/api/checkout` и в `_finalize_paid_order`).
  - Реализован приём и управление алертами поддержки (`/api/support/alerts`, `/api/support/my-alerts`, `/cp-7x2` вкладка «Алерты» с нумерацией от `1`), кнопка `Назад к подпискам` отцентрирована под `Оплатить`, проведена валидация длины полей, CSRF- и rate-limit проверки.

### Изменённые и добавленные файлы (релиз `v0.3.4`)
| Область | Файл / каталог | Назначение изменений |
|---|---|---|
| Авторизация, рефералы, поддержка | `src/auth/mod.rs` | `WinHTTP`-клиент `dotabooster.online`, `auth_session.json`, `spawn_generate_referral`, `spawn_submit_support_alert`, `spawn_prepare_clipboard_bug_screenshot`, `spawn_fetch_my_alerts`, `TELEGRAM_URL` |
| Дизайн / UI | `src/ui/mod.rs` | `DotaBoosterShell`, центрированный спиннер `Ожидание игры...`, вкладка «Нашел баг ?» + «Мои обращения», реферальная карточка `centered_wrapped_text`, очистка лишних кнопок и синхронизация с сайтом |
| Дизайн / Виджеты | `src/ui/visuals.rs` | `AppTheme::slug()`, миникарта `dota_minimap_texture`, иконки вражеских вардов, `draw_toast_preview_card`, `SidebarIcon`, процедурные фоны `hero_card_backdrop_mesh`, `AvatarFrame`, `NickBadge`, `BannerBackground` |
| Точка входа / Сборка | `src/main.rs`, `Cargo.toml`, `Cargo.lock`, `.gitignore` | Версия **`0.3.5`**, `DotaBoosterShell`, `LOGIN_WIN_W/H = 1300×800`, игнор локальных web БД (`site/users.db*`) |
| Распознавание / CV | `src/vision/wgc.rs`, `src/vision/ocr.rs`, `src/vision/mod.rs` | Проверка безрамочного WGC (`border_blocked`), `release_session()`, `SWP_NOOWNERZORDER`, 2-этапный ZNCC, WinRT OCR по `Tab`, 183-портретный атлас |
| Оверлей | `src/overlay/mod.rs` | Тематический HUD `548×68`, доска тренера `940×344` с талантами (`talent_title`/`talent_detail`), широкая пилюля прокачки `436px`, `became_dota_fg` и `SWP_NOOWNERZORDER` |
| Бэкенд / GSI / Мета | `src/steam/mod.rs`, `src/meta/mod.rs`, `src/gsi/server.rs`, `src/gsi/types.rs` | `neutral_enhancement` (7.38+), быстрый `200 OK` до дампа, GSI cfg `buildings=0`/`couriers=0`, `ensure_hero_talent_winrates` (OpenDota Explorer + `talents_cache`), `synced_clock_now()` |
| Тренер и пул | `src/coach/mod.rs`, `src/coach/build.rs`, `src/coach/wards.rs`, `src/coach/draft.rs` | `assets/hero_talents.json` (таланты 128 героев), лотосы `<15:00`, первый стак `:55`, `WardAdvisor` кулдаун и союзные варды, ситуативные слоты, чистые описания угроз |
| Ресурсы | `assets/hero_talents.json`, `assets/dota_minimap.png`, `assets/badges/*.png`, `assets/portraits_atlas.png` | База талантов 128 героев, реальная миникарта, 6 значков профиля и 183-портретный атлас |
| Озвучка и клипы | `src/audio/mod.rs`, `assets/voice/altushka/*.wav`, `assets/voice/anime/*.wav` | 38×2 WAV `24 kHz`, Verhelst–Roelands WSOLA, WinRT `SpeechSynthesizer` (`Irina`/`Pavel`), фонетика `:55`/`:53` и обход старых клипов для новых стаков |
| Веб-платформа | `site/app.py`, `site/static/*`, `site/amvera.yml`, `site/README.md` | FastAPI + Three.js 3D + ЮKassa v3, `/api/referral/*` (+10 дн. с жёстким анти-саморефералом), верхний тост `.site-toast`, `/api/support/*`, `/cp-7x2` (пользователи, подписки, промокоды, алерты), баннер cookie и Яндекс Метрика |

### 14. Тема «Бургунди», прокси обновлений, «Мои герои» и увеличенные оверлеи (`v0.3.5` — `v0.3.6`)
- **Увеличенные и высококонтрастные внутриигровые оверлеи (`src/overlay/mod.rs`)**:
  - **Верхний HUD, пилюля прокачки и тост (`LOGICAL_W = 720`, `render_overlay_frame`, `compute_overlay_logical_height`)**: высота карточки HUD увеличена до `102px`, портрет `42×42`, полосы HP/MP `3px`, укрупнены заголовок героя (`16px`), статус/выкуп (`13px`), КДА (`13.2px`), золото (`12px`), нижние метрики телеметрии (`11.6–12.2px`), пилюля скилла (`468×40`, текст `14px`) и автономное уведомление (`476×68`); добавлена осветлённая палитра подписей `bright_muted` и более чёткая рамка карточек.
  - **Окно сборки над инвентарём (`compute_build_window_layout`, `render_build_window`)**: размер слотов увеличен до `72×74` (иконки `54×37`, отступ `8px`), полоса контр-слотов расширена до `34px`, нижняя панель «По ситуации» — до `32px`, увеличены шрифты заголовков (`13.2px`), названий предметов (`9.4px`), цены/тайминга (`9px`) и чипов контр-предметов/ситуативных предметов (`10.4–10.6px`), улучшена видимость подписей и шевронов.
  - **Полоса врагов и маркеры миникарты (`hwnd_minimap`, `render_minimap_overlay`)**: окно расширено с боковым запасом `pad_px = 22` и `strip_h = 66px * ms`; полоса присутствия увеличена до `56px` по высоте, круглые иконки врагов — до `30px`, бейджи статуса (`ВИДНО`, таймер MIA, `—`) укрупнены до `10.6px` в пилюле `15.5px` с ярким контрастом; увеличены метки `OBS`/`SEN`, `ВАРД` и `{}с`.
  - **Двухкарточная «Доска тренера» (`BOARD_W = 1020`, `BOARD_H = 330`, `render_coach_board`)**: чистая двухкарточная компоновка (без логотипа внутри доски) увеличена примерно на 20–25%, укрупнены иконка скилла (`44px`), карточка таланта (`90px`, `13.4 / 12px`), строка нейтралки (`12px`), нижняя телеметрия (`11.6–12.4px`) и все 5 строк «Угрозы соперника» (`row_h = 43px`, иконки `26px`, текст `12.8px`, яркие теги контрмер `11.6px`).
- **Цветовая тема «Бургунди» (`src/ui/visuals.rs`, `site/static/styles.css`, `site/app.py`, `site/static/*.html`)**:
  - Тема `EmeraldGrove` («Изумруд») заменена на **«Бургунди»** (`AppTheme::Burgundy`, `slug = "burgundy"`, обратная совместимость через `#[serde(alias = "EmeraldGrove")]`), а также добавлена тема `[data-theme="burgundy"]` на сайт и страницу оплаты `/checkout`.
- **Автообновление через `dotabooster.online` и загрузка «Топ меты» (`src/auth/mod.rs`, `src/meta/mod.rs`, `src/ui/mod.rs`, `site/app.py`)**:
  - В `fetch_latest_release_info` и `spawn_install_release_update` добавлен резервный маршрут `dotabooster.online/api/latest-release` и потоковый прокси `/download?proxy=1` (`_resolve_latest_github_tag_html` + `StreamingResponse`) для пользователей без прямого доступа к GitHub CDN; добавлен экран установки обновления (`render_updating_screen`) и кнопка обновления `header_update_pill` слева от переключателя темы, синхронизированная с активной темой приложения.
  - В `src/meta/mod.rs` приоритезирована загрузка `/api/heroStats` перед тяжёлым словарём предметов, добавлены `refresh_in_flight`, таймауты `WinHttpSetTimeouts` и повторная попытка в `opendota_get`.
- **Приоритеты «Мои герои», Главная и плавные анимации (`src/coach/draft.rs`, `src/ui/mod.rs`, `src/ui/visuals.rs`)**:
  - В `HeroPoolPrefs` добавлены ранги избранных и управление порядком (`favorite_rank`, `role_favorites`, `move_favorite`, `move_ignored`), отображение выбранных героев в блоке `ТВОИ ГЕРОИ НА {РОЛЬ}` на Главной (`draw_hero_card_tile` с круговым бейджем `#1`), центрирование текста в бейджах (`draw_centered_circle_badge`) и иконки миникарты в списке героев (`hero_minimap_icon_widget`).
  - В окне входа и регистрации (`render_login_window`, `smooth_anim_f32`) добавлены плавные анимации переключения и появления, убрано поле реферального кода из формы регистрации; версия в `Cargo.toml` обновлена до **`0.3.6`**.

### Изменённые файлы (релиз `v0.3.6`)
| Область | Файл | Что изменено |
|---|---|---|
| Внутриигровой оверлей | `src/overlay/mod.rs` | Увеличены размеры и яркость текста всех 4 окон: HUD (`720×102`), Сборка (`72×74` / `34px` / `32px`), Полоса врагов миникарты (`56px` / `30px`), Доска тренера (`1020×330`) |
| Интерфейс и анимации | `src/ui/mod.rs` | Экран обновления `render_updating_screen`, кнопка `header_update_pill`, «Мои герои» с приоритетами/иконками миникарты, блок Главной под роль, анимации входа (`smooth_anim_f32`), чистка формы регистрации |
| Темы и виджеты | `src/ui/visuals.rs` | Замена `EmeraldGrove` на `AppTheme::Burgundy`, `draw_hero_card_tile`, `draw_centered_circle_badge`, `contrast_fg_on` |
| Автообновление | `src/auth/mod.rs` | Резервный канал `fetch_latest_release_via_site` и скачивание через `fallback_url` (`/download?proxy=1`), `WinHttpSetTimeouts` |
| Мета и драфт | `src/meta/mod.rs`, `src/coach/draft.rs` | Ускоренный `/api/heroStats` + `refresh_in_flight` + ретраи `opendota_get`; приоритеты и бонусы `favorite_rank` |
| Сайт и конфигурация | `site/app.py`, `site/static/*`, `Cargo.toml`, `README.md`, `AGENT_GUIDE.md` | Стриминг-прокси `/download?proxy=1`, тема `[data-theme="burgundy"]`, версия `0.3.6` и актуальная документация |

---

## Сборка и запуск

Требуется Windows и установленный Rust toolchain (MSVC), а также Windows SDK (`rc.exe`) для встраивания иконки `.exe`.

```powershell
cargo check --bin dotabuster
cargo test
cargo build --release
```

Собранный бинарный файл находится в `target\release\dotabuster.exe` (релизная копия — `DotaBooster.exe`).

> **Для работы оверлея поверх Dota 2** выберите в настройках игры режим **«Окно без рамки»** (Borderless Window) или **«В окне»**, а в параметрах запуска Steam при необходимости добавьте `-gamestateintegration`.

## Документация для разработчиков и AI-агентов

Подробное техническое описание архитектуры, потоков, протокола GSI, оверлея и правил внесения изменений см. в [AGENT_GUIDE.md](AGENT_GUIDE.md).
