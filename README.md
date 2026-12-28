# DotaBooster

Настольный компаньон для **Dota 2** на Rust (Windows) с интеграцией через **Game State Integration (GSI)**, живой аналитикой сборки и драфта на базе OpenDota API и прозрачным Win32-оверлеем поверх игры.

## Основные возможности

- **Локальный GSI-сервер (`127.0.0.1:47520`)**: получает состояние матча, драфта, способностей, инвентаря, событий, миникарты (`minimap_objects`, `spectator_heroes`) и Рошана в реальном времени без внедрения в память игры; сбрасывает последний сырой пакет в `%LOCALAPPDATA%\DotaBuster\logs\gsi_latest.json`.
- **Автонастройка Steam / Dota 2**: находит библиотеку Steam через реестр Windows и `libraryfolders.vdf`, создаёт и автоматически обновляет устаревший `gamestate_integration_dotabuster.cfg` (`buffer 0.0`, `throttle 0.1`), проверяет флаг `-gamestateintegration`, видеорежим и подхватывает пользовательские настройки миникарты из `user_convars.vcfg` (`DotaUserSettings`).
- **Аппаратный захват и распознавание (`Windows.Graphics.Capture` + Tab OCR + 183 портрета)**: быстрый GPU ROI-захват топбара/миникарты (`wgc.rs`), нативный фоновый `Windows.Media.Ocr` для таблицы `Tab` (`ocr.rs`), встроенный атлас `183` портретов Arcana/Persona, детектор вражеских вардов, трекинг пропавших героев и `__mm_*` маркеров последней позиции.
- **Мета и живые сборки (OpenDota + Steam CDN)**: подгружает статистику героев, популярные сборки, средние тайминги предметов (`/api/scenarios/itemTimings`), составы матчей (`/api/live`), контрпики и кэширует JSON и PNG-иконки локально в `%LOCALAPPDATA%\DotaBuster\cache`.
- **Ролевые таймеры, сборки и алерты**: отслеживает руны (воды 2:00/4:00, усиления 6:00+, мудрости 7:00+, богатства), лотосы (автоотключение лотосов на миде и мидовых рун для саппортов/керри), Терзателя, Рошана/Аегис, стаки, ролевой вардинг (`WardAdvisor`), покупку/нехватку выкупа (`До горна`, `Выкуп ОК`, `Выкуп КД`), отсутствие TP, нехватку BKB, ситуативные предметы для всех 128 героев и приоритеты кражи/морфа (`Rubick` / `Morphling`).
- **Win32-оверлей поверх окна Dota 2** (`Окно без рамки` / `В окне`):
  - Прозрачные не-блокирующие уведомления (`WS_EX_LAYERED | WS_EX_TRANSPARENT`) и мини-HUD в углу с настраиваемым размером (`50%–150%`) и прозрачностью (`25%–100%`), очищенный от наложения с баннером «До горна».
  - Горизонтальная панель сборки прямо над инвентарём (`compute_build_window_layout`) с иконками врагов на контр-слотах, полоса присутствия врагов и маркеры миникарты (`hwnd_minimap`), меню выбора роли в главном меню игры (`hwnd_menu`), а также 3-колоночная **Доска тренера** по горячей клавише (`Тильда (~)` / `Alt + X` / `F9`) и боковая мини-панель управления (`hwnd_dock`).
- **Голосовые подсказки и звуковые сигналы**: синтезированные WAV-сигналы (`winmm::PlaySoundW`), два встроенных офлайн-пакета озвучки (по 36 клипов `24 kHz` WAV через Silero TTS — **«Аниме»** и **«Альтушка»**) и локальный диктор **«Грязнулька»** (`System.Speech` TTS) с WSOLA-растяжением речи по скорости (`50%–150%`), настройкой громкости и мгновенным предпрослушиванием.
- **Темы оформления и кастомизация профиля**: 5 встроенных цветовых тем (**Багряная**, **Полночь**, **Изумруд**, **Пустота**, **Золото**), вкладка «Аккаунт» с загрузкой своего фото аватара (PNG/JPEG), выбором 10 анимированных рамок, 9 значков у ника и 6 фонов баннера.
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

### Изменённые и добавленные файлы (текущий релиз)
| Область | Файл / каталог | Назначение изменений |
|---|---|---|
| Авторизация и апдейтер | `src/auth/mod.rs` | `WinHTTP`-клиент сайта `dotabooster.online`, авто-сессия `auth_session.json`, регистрация, `SubscriptionInfo`, самообновление из GitHub Releases |
| Дизайн / UI | `src/ui/mod.rs` | `DotaBoosterShell`, экран входа/регистрации, верхний тост `render_login_top_toast`, `Оформить Pro →` рядом с ценой, карточка подписки и выравнивание «Оформление профиля» в «Аккаунт», WGC/OCR/контр-слоты |
| Дизайн / Виджеты | `src/ui/visuals.rs` | `AppTheme::slug()`, `draw_eye_icon`, `SidebarIcon`/`draw_sidebar_icon`, процедурные фоны `hero_card_backdrop_mesh`, `AvatarFrame`, `NickBadge`, `BannerBackground`, `HERO_POOL_TILE_H = 150.0` |
| Точка входа / Сборка | `src/main.rs`, `Cargo.toml`, `Cargo.lock`, `.gitignore` | Версия `0.3.2`, `DotaBoosterShell`, `LOGIN_WIN_W/H = 1300×800`, игнор локальных web БД (`web/users.db*`, `site/users.db*`) |
| Распознавание / CV | `src/vision/wgc.rs`, `src/vision/ocr.rs`, `src/vision/mod.rs` | Аппаратный WGC ROI-захват, WinRT OCR по `Tab`, 183-портретный атлас, детектор вардов и MIA-маркеры |
| Оверлей | `src/overlay/mod.rs` | Позиция сборки над инвентарём, `BuildCounterPin.hero_icon`, aspect-crop портретов, HUD и `db_avatar` во всех окнах |
| Бэкенд / Сборка | `src/steam/mod.rs`, `src/meta/mod.rs`, `src/gsi/server.rs` | Чтение `user_convars.vcfg`, `itemTimings`, `/api/live`, дамп `gsi_latest.json`, `SingleInstanceGuard` |
| Тренер и пул | `src/coach/draft.rs`, `src/coach/build.rs`, `src/coach/mod.rs`, `src/coach/heroes.rs` | Пул 15 героев на роль; ситуативные предметы для 128 героев; тайминги слотов, `Rubick`/`Morphling` угрозы, выкуп и алиасы `Bex & Bogg` |
| Ресурсы | `assets/badges/*.png`, `assets/portraits_atlas.png`, `assets/portraits_index.json` | 6 значков профиля и 183-портретный атлас |
| Озвучка и клипы | `src/audio/mod.rs`, `assets/voice/altushka/*.wav`, `assets/voice/anime/*.wav` | `VoiceNarrator` (`Gryaznulka`, `Altushka`, `Anime`), 36×2 WAV `24 kHz`, Verhelst–Roelands WSOLA и `play_wav_async` |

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
