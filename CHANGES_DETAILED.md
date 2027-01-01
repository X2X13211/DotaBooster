# Полный детализированный журнал всех изменений (функционал + визуал + ассеты)

Этот документ фиксирует **абсолютно каждое изменение** в репозитории относительно базового состояния ветки [`develop_branch_1`](https://github.com/X2X13211/DotaBooster/tree/develop_branch_1) (коммит `60077b27`) — включая слияние визуального редизайна из `main` (`b53b9bac`) и все последующие доработки логики, компьютерного зрения, оверлеев, озвучки, сборок и тестов.

---

## Сводка по всем изменённым и добавленным файлам (102 файла)

| Статус | Путь | Область |
|---|---|---|
| Изменён | [`Cargo.toml`](./Cargo.toml), [`Cargo.lock`](./Cargo.lock) | Фича `"jpeg"` в крейте `image = "0.25"` для загрузки JPEG-аватарок профиля |
| Добавлен | [`assets/hero_talents.json`](./assets/hero_talents.json) | База скиллов (`Q/W/E/D/R`), порядков прокачки и 4 тиров талантов (10/15/20/25) с русской локализацией для всех 128 героев и предзагруженными винрейтами OpenDota для 26 героев |
| Изменён | [`src/overlay/mod.rs`](./src/overlay/mod.rs) | Новый тематический верхний HUD (`548×68`), окно оверлея драфта `hwnd_draft` (`584×166`), переработанное меню выбора роли в главном экране `hwnd_menu` (`356×62/158`, убран фон под логотипом `DB` и 3 кнопки справа, плавная 60-FPS анимация), расширенная пилюля скиллов (`436×38`, 12 сек), карточка талантов `ТАЛАНТ (МАКС. ВИНРЕЙТ)` в доске `CoachBoardData`, шейдинг градиентов/бликов `draw_themed_capsule`, адаптивные цвета тостов |
| Изменён | [`src/ui/visuals.rs`](./src/ui/visuals.rs) | 5 цветовых тем `AppTheme` (`CrimsonDark`, `MidnightBlue`, `EmeraldGrove`, `VoidAmethyst`, `ImmortalGold`), структура `ThemePalette`, процедурные SDF-карточки героев `hero_card_backdrop_mesh`, `AvatarFrame`, `NickBadge`, `BannerBackground`, 7 иконок бокового меню `SidebarIcon`, единая кнопка `sidebar_nav_pill`, `HERO_POOL_TILE_H = 150.0` |
| Изменён | [`src/ui/mod.rs`](./src/ui/mod.rs) | Мгновенная прокачка скиллов с `PreGame` (фонтан) и на уровнях без блокировки потока (`request_ability_icon` + предзагрузка), карточка талантов с винрейтами (`format_talent_board_card`), ленивый запрос `ensure_hero_talent_winrates`, раздельный вывод нейтрального артефакта/чар, скрытие HUD в `PostGame`; тематизация + селектор тем, вкладка «Аккаунт» (`GetOpenFileNameW`), 1:1 часы `synced_clock_now`, оверлей драфта и `collect_enemy_context` |
| Изменён | [`src/coach/mod.rs`](./src/coach/mod.rs) | Движок 128 героев и талантов (`hero_talent_db`, `hero_talent_recommendation`, `suggest_skill_from_db`, `register_live_talent_stats`, мгновенный `SkillAdvisor` с `PreGame` фонтаном и 10/15/20/25 талантами), стаки `:55/:53`, отключение лотосов с 15:00, чистая метка выкупа без «ОК», строгий триггер смока только при 3–4 врагах + изолированном коре (без `2-1-2`), однократный low-HP, счётчик кастов Q (Viper) и тактические алерты |
| Изменён | [`src/coach/build.rs`](./src/coach/build.rs) | Понятный новичкам текст карточек угроз (без жаргона), ситуативные слоты 128 героев, разнообразные старты на 600з с резервом Bottle, `hero_uses_bottle`, `hero_accepts_counter` |
| Изменён | [`src/coach/draft.rs`](./src/coach/draft.rs) | Пул 15 героев на роль, `fit_pct`, `offline_meta_role_bonus`, `recommend_draft_overlay_picks` (минимум 5 героев + топ-5 меты при скрытых пиках в Bots/Turbo) |
| Изменён | [`src/coach/wards.rs`](./src/coach/wards.rs) | Запрет ранних/прегейм вардов до `InProgress && clock >= 55`, авто-снятие метки через 30 сек и интервал 2 мин (`120` сек), локационный выбор вардов для роуминга/лайнинга саппорта, `stash_items`, союзные варды, строгий мид-коридор и окно мид ХГ `55..=94` |
| Изменён | [`src/vision/mod.rs`](./src/vision/mod.rs) | Освобождение WGC вне матча/при `PostGame`/`IsHungAppWindow` (`release_wgc_session`), `FALLBACK_CACHE` (`140ms`), 2-этапный ZNCC, `accept_minimap_sighting_with_jump_guard`, `dead_topbar_enemies`, 1с панелька и `tracked_enemy_snapshots_from_strip` |
| Изменён | [`src/vision/wgc.rs`](./src/vision/wgc.rs) | Предпроверка запрета жёлтой рамки до `StartCapture()` (`border_blocked`), корректное закрытие в `Drop` и `release_session()`, `is_session_healthy` |
| Изменён | [`src/gsi/types.rs`](./src/gsi/types.rs) | Раздельный разбор `neutral_item` (`neutral0`) и чар `neutral_enhancement` (`neutral1` / `item_enhancement_*`), парсинг `stash_items` и метка `received_at` |
| Изменён | [`src/gsi/server.rs`](./src/gsi/server.rs) | Моментальный ответ `200 OK` до дискового дампа `maybe_dump_gsi_latest` и 1:1 синхронизация часов (`clock_anchor`, `synced_clock_now`) |
| Изменён | [`src/steam/mod.rs`](./src/steam/mod.rs), [`src/meta/mod.rs`](./src/meta/mod.rs) | Отключение `"buildings" "0"` / `"couriers" "0"` в GSI-конфиге, неблокирующий кэшированный фетчер винрейтов талантов `MetaService::ensure_hero_talent_winrates`, `#[allow(dead_code)]` и `match_id` в `/api/live` |
| Изменён | [`src/audio/mod.rs`](./src/audio/mod.rs) | Офлайн-озвучка (`Gryaznulka`/`Altushka`/`Anime`), WSOLA + `play_wav_async`, 38×2 встроенных WAV + `water_*_nobottle.wav`, WinRT `SpeechSynthesizer` (`Irina`/`Pavel`), произношение стаков `:55/:53` и 128 героев |
| Изменён | [`README.md`](./README.md), [`AGENT_GUIDE.md`](./AGENT_GUIDE.md), [`CHANGES_NON_VISUAL.md`](./CHANGES_NON_VISUAL.md), [`CHANGES_DETAILED.md`](./CHANGES_DETAILED.md) | Актуальная документация архитектуры и полный перечень всех изменений в ветке |
| Добавлено (6 шт.) | [`assets/badges/`](./assets/badges/) | `badge_aa.png`, `badge_axe.png`, `badge_rapier.png`, `badge_roshan.png`, `badge_void.png`, `badge_wk.png` |
| Добавлено (76 шт.) | [`assets/voice/altushka/*.wav`](./assets/voice/altushka/), [`assets/voice/anime/*.wav`](./assets/voice/anime/) | Полный набор 38×2 WAV (`24 kHz`, 16-bit mono PCM), включая `water_soon_nobottle.wav` и `water_spawn_nobottle.wav` |

---

## Подробный разбор всех изменений по подсистемам

### 1. Визуальный стиль, темы и главное окно приложения (`src/ui/visuals.rs`, `src/ui/mod.rs`, `assets/badges/`)
- **5 цветовых тем (`AppTheme`)**:
  - `Багряная` (`CrimsonDark`), `Полночь` (`MidnightBlue`), `Изумруд` (`EmeraldGrove`), `Пустота` (`VoidAmethyst`), `Золото` (`ImmortalGold`).
  - Глобальная синхронизация `set_active_app_theme` / `active_app_theme` / `active_theme_palette`, обновление всех палитр `palette::*` и виджетов (`apply_visual_style`, `pts_setting_card_frame`, `pts_setting_icon_badge`, `header_theme_dropdown_button`, `header_window_ctrl_button`).
- **Левая панель навигации и карточки пула героев**:
  - Единый хелпер `sidebar_nav_pill` с высотой кнопок `45 px` (`NAV_CORNER = 15`), иконкой `20 px` (`SidebarIcon` для всех 7 вкладок: `Home`, `Meta`, `Draft`, `Overlay`, `Match`, `MyHeroes`, `Settings`), шириной сайдбара `248 px`.
  - С плашки `Бесплатный доступ` удалён лишний боковой стикер.
  - Карточки героев (`draw_hero_pool_tile`, `HERO_POOL_TILE_H = 150.0`) рисуются на процедурных SDF-сетках (`sdf_grid_mesh`, `hero_card_backdrop_mesh`, `hero_card_name_fade_mesh`) с подсветкой по основному атрибуту (`Strength`/`Agility`/`Intelligence`/`Universal`), орбитальным ореолом и плавным затуханием снизу.
  - Во вкладке «Мета и сборки» добавлен блок «Ситуативные предметы» под «Поздней игрой»; во вкладке «Драфт» проценты выведены из `rec.fit_pct`.
- **Вкладка «Аккаунт» и загрузка собственного фото**:
  - `AccountProfileCfg` сохраняется в `%LOCALAPPDATA%\DotaBuster\account_profile.json`, собственное фото — в `account_avatar.png`.
  - Выбор изображения через нативный Windows-диалог (`GetOpenFileNameW`, `spawn_avatar_file_picker`, `make_circular_avatar_color_image`, поддержка PNG и JPEG через `image` `features = ["png", "jpeg"]`).
  - 10 анимированных рамок аватара (`AvatarFrame`), 9 значков у ника (`NickBadge` + `assets/badges/badge_*.png`), 6 фонов баннера (`BannerBackground`).

### 2. Внутриигровые Win32-оверлеи (`src/overlay/mod.rs`)
- **Переработанная верхняя HUD-панель (`hwnd_toast` / `render_overlay_frame`)**:
  - Ширина `LOGICAL_W = 548.0`, высота блока HUD `68.0 * scale`, отрисовка через стеклянную капсулу `draw_themed_capsule` (`fill_rounded_rect_grad_v`, `stroke_rounded_rect`, левая акцентная полоска и движущийся блик shimmer в цветах активной `AppTheme`) с обновлением анимации каждые `125 ms` (`last_hud_pulse_redraw`).
  - **Левый кластер**: круглёный портрет активного героя (`30×30`) с цветной рамкой по текущему % HP (зелёный / золотой / красный) и мини-значком `db_avatar` в углу, часы матча + уровень (`у.X`), микро-полосы **HP** (`pal.green`/`pal.gold`/`pal.red`) и **MP** (`pal.blue`).
  - **Верхняя строка**: 2 плашки ближайших таймеров с пульсирующей точкой при `hot` и цветной бейдж статуса выкупа / Рошана справа (`Выкуп ОК · Nз` / дефицит / Рошан).
  - **Нижняя строка**: капсула роли (`Мид`, `Керри` и др.), `КДА`, `Крипы/GPM`, синяя капсула оставшихся кастов Q (`Q ×N`, например для Viper) или следующий ключевой слот с примерной минутой (`next_item_badge`), а справа — плашка темпа фарма со встроенным прогресс-метром.
- **Новый оверлей выбора героя — Драфтер (`hwnd_draft`, `render_draft_overlay`)**:
  - Размеры `DRAFT_W = 584.0`, `DRAFT_H = 166.0`, позиционируется под сеткой героев / кнопкой «НАУГАД» (`x ≈ 0.365 * vp_w - w/2`, `y ≈ 0.742 * vp_h`).
  - Показывается только на стадии выбора героев (`MatchPhase::Drafting` при ещё не зафиксированном `hero.name.is_empty()`), автоматически подавляя `hwnd_menu` пока открыт.
  - Верхняя тематическая капсула: логотип `db_avatar`, 5 кликабельных кнопок переключения роли (`HotkeyEvent::MenuSelectRole`) с анимацией наведения и бейдж режима (`Топ-5 мета (Боты/Турбо)` при скрытых врагах или число обнаруженных врагов).
  - 5 карточек героев (`#1`..`#5`): портрет, кликабельная звезда избранного (`HotkeyEvent::DraftToggleFavCard` с мгновенным сохранением в `HeroPoolPrefs`), цветной бейдж `fit_pct%`, пропорциональная шкала рейтинга внизу и нижняя строка причины рекомендации при наведении курсора.
- **Меню главного экрана (`hwnd_menu`) и доска тренера (`CoachBoardData`)**:
  - Убрана прямоугольная подложка под логотипом `DB`, удалены 3 кнопки справа; оставлены логотип и увеличенный селектор роли (`MENU_W = 356.0`, `MENU_H_COLLAPSED = 62.0`, `MENU_H_EXPANDED = 158.0`) с плавной 60-FPS анимацией (`~16ms`) дышащего ореола, бликов и карточек ролей; цветовая заливка полностью привязана к `AppTheme`.
  - Пилюля прокачки скиллов расширена до `436px` (`Duration::from_secs(12)`), а в колонке 1 доски тренера добавлена карточка `ТАЛАНТ (МАКС. ВИНРЕЙТ)` (`talent_title`, `talent_detail`).
  - Прогон `embeds_and_draws_db_avatar_in_dock_hud_and_board` в `src/overlay/mod.rs` тестирует рендер `Menu`, `Toast`, `HUD` и `Draft` оверлеев во всех 5 темах `AppTheme::ALL`.

### 3. Логика драфта, сборок, вардов, прокачки скиллов, талантов и уведомлений (`src/coach/*`, `assets/hero_talents.json`)
- **Мгновенная прокачка и таланты по всем 128 героям (`assets/hero_talents.json`, `src/coach/mod.rs`)**:
  - Встроена база скиллов и талантов по всем 128 героям с русской локализацией и порядком прокачки; для 26 героев винрейты талантов вшиты из OpenDota, остальные добираются лениво через `MetaService::ensure_hero_talent_winrates` и кэшируются в `%LOCALAPPDATA%\DotaBooster\talents_cache`.
  - `SkillAdvisor::evaluate` срабатывает с фонтана (`PreGame`) и на каждом новом уровне без задержек (`0ms`, асинхронные иконки `request_ability_icon`), а на уровнях `10 / 15 / 20 / 25` советует ветку с лучшим винрейтом.
- **Исправления геймплейной логики после игрового теста**:
  - Запрет любых вардов до `InProgress && clock >= 55`, авто-снятие метки через 30 сек и интервал напоминания 2 мин; привязка роуминг/лайнинг-вардов к координатам `player_uv` (`src/coach/wards.rs`).
  - Смок-алерт саппорта строго при стяжке `>= 3` врагов и изолированном Мидере/Керри (`2-1-2` подавлено); первый стак на `:55`, последующие на `:53`; отключение лотосов с 15:00 (`clock >= 900`); удаление `"ОК"` из бейджа выкупа; понятные новичкам карточки угроз без жаргона.
- **Драфтер, стартовые закупы и 5v5-сборка (`src/coach/draft.rs`, `src/coach/build.rs`)**:
  - `HERO_POOL` на 15 героев на роль, `fit_pct`, `recommend_draft_overlay_picks` (5+ героев, топ-5 меты при скрытых пиках в Bots/Turbo); разнообразные стартовые закупы на 600з с резервом под Bottle, `hero_uses_bottle`, `hero_accepts_counter` и ситуативные слоты на 128 героев.

### 4. Компьютерное зрение, GSI, Steam и голосовой движок (`src/vision/*`, `src/gsi/*`, `src/steam/mod.rs`, `src/audio/mod.rs`, `src/ui/mod.rs`)
- **Стабильность захвата и отсутствие вылета Dota 2 после матча (`src/vision/wgc.rs`, `src/vision/mod.rs`, `src/gsi/server.rs`, `src/steam/mod.rs`)**:
  - Предпроверка запрета жёлтой рамки захвата до `StartCapture()` (`SetIsBorderRequired(false)` + `IsBorderRequired() == false` -> `border_blocked`).
  - Немедленное освобождение WGC-сессии (`release_wgc_session()`) вне матча / на `PostGame` / при свёрнутом или зависшем окне (`IsHungAppWindow`), корректный `Drop for WgcSessionState`, мгновенный `200 OK` в GSI до записи логов и отключение лишних секций `"buildings" "0"` / `"couriers" "0"` в GSI `.cfg`.
- **CV и синхронизация панельки (`src/vision/mod.rs`, `wgc.rs`, `src/ui/mod.rs`)**:
  - Кэшированный 2-этапный ZNCC (`PreparedMinimapTmpl`), сохранение живости WGC ROI-сессии (`is_session_healthy`), анти-телепорт фильтр (`accept_minimap_sighting_with_jump_guard`), фильтр мёртвых врагов (`dead_topbar_enemies`), мгновенное снятие меток пропажи при появлении и частота обновления 1 раз в секунду, `FALLBACK_CACHE` (`140ms`).
  - Единый источник слотов `resolved_strip_slots` и `tracked_enemy_snapshots_from_strip`: уведомления используют строго тот же статус видимости/MIA, что и панелька врагов над миникартой.
- **1:1 часы и раздельные нейтралки в GSI (`src/gsi/types.rs`, `server.rs`)**: `received_at`, `stash_items`, `neutral_item` (`neutral0`) vs `neutral_enhancement` (`neutral1` / `item_enhancement_*`), `clock_anchor`, `update_clock_anchor` (-45ms), `synced_clock_now`.
- **Аудио и диктор (`src/audio/mod.rs`, `assets/voice/*`)**:
  - 38×2 встроенных 24kHz PCM WAV-клипа (`anime` + `altushka`), включая 4 клипа без упоминания Bottle для рун воды (`water_{soon,spawn}_nobottle.wav`).
  - Классический Verhelst–Roelands WSOLA + `play_wav_async`/`stop_wav_playback`; озвучивание `:55` и `:53` в `format_tts_line`, полная фонетика 128 героев и передача динамических реплик в **WinRT `SpeechSynthesizer`** (`Microsoft Irina` / `Microsoft Pavel`).

---

## Итоговая проверка и релизная сборка
- `cargo test --release --bin dotabuster`: **63 passed; 0 failed; 1 ignored** (`meta::tests::live_winhttp_fetches_opendota`), 0 новых предупреждений Rust.
- `cargo build --release --bin dotabuster` → собран `target\release\dotabuster.exe` / `target\release\DotaBooster.exe`.

---

## Обновление после коммита `b1d41c2b` (все доработки в ветке `develop_branch_1`)

### Изменённые файлы (9 файлов кода + документация)
| Файл | Суть изменений |
|---|---|
| [`src/coach/mod.rs`](./src/coach/mod.rs) | Отводы саппортов (`:15` / `:45` по отпушу волны, пропуск раннего 0:15), одноразовый алерт ТП на фонтане, `CombatTracker`, целостный анализ маны (`evaluate_hero_mana_status` по полному прокасту `Q+W+E+R` + активные предметы + защита `.then(\|\|)`), отключение вардов/рун усиления после `35:00` (`clock >= 2100`), Рошан `480..=660с` + ранний слив/трата Аегиса, ночь/катапульты/4+ MIA смок, **Страж выкупа** (`BuybackStatus`, потеря/тонкий резерв), **умный подбор нейтралки и чар** (`evaluate_neutral_advisor`), расширенная **«Карточка матча»** (`PostGameTracker`/`PostGameSummary`: исход, XPM, 4 шкалы, бейджи, цель на след. матч) |
| [`src/coach/build.rs`](./src/coach/build.rs) | Обновление стартовых закупов под Dota2ProTracker; ролевой/героический приоритет фокуса в замесе за 3 секунды (`FocusTargetChip`, `FocusPriorityAdvice::primary`/`avoid`, `build_focus_priority_advice_for`) |
| [`src/coach/draft.rs`](./src/coach/draft.rs) | Механики драфтера из PTS Booster: командный процент победы пика (`DraftAdvice::ours_win_pct`), `ally_synergy_and_balance_bonus` и `compute_team_draft_winchance` |
| [`src/coach/wards.rs`](./src/coach/wards.rs) | Живые таймеры жизни своих Observer (`360с`) и Sentry (`420с`) вардов на миникарте (`TrackedFriendlyWard`, `update_friendly_ward_timers`), мгновенное удаление при деварде |
| [`src/vision/mod.rs`](./src/vision/mod.rs) | Реальная сетка All Pick в `scan_draft_header_teams` (`106×34`, шаг ~133 px) и отключение `scan_topbar_teams` на драфте; подавление 1-кадровых фантомов и ложных MIA-меток (`minimap_discovered_enemies >= 3`, порог `0.72` / `+0.05`, `rgb_patch_std >= 20.0`, `count >= 28` в `find_minimap_enemy_hero_clusters_scaled`, `seen_hits >= 2` для MIA, лимит 25с для неизвестных меток); инкрементальный разбор `console.log` для Рошана/Аегиса (`extract_combat_log_roshan_events`, `take_console_roshan_events`) |
| [`src/gsi/types.rs`](./src/gsi/types.rs) | `NormalizedDraft.player_team_is_radiant` (определение стороны до выбора героя) и поддержка `roshan_state` / `roshan_state_end_seconds` / `events` |
| [`src/overlay/mod.rs`](./src/overlay/mod.rs) | Точное центрирование колец и живых таймеров вардов на миникарте (`MinimapFriendlyWardPin`, `stroke_arc_ring`); полупрозрачность панелей в замесе (`set_combat_state`); процент пика `ПИК X%` и сводка врагов в оверлее драфта; жёлтая подсветка Стража выкупа в HUD (`status_warning`); нижняя 3-сек. строка Фокуса / Стража выкупа в окне сборки (`compute_build_window_layout_ext`); отдельное постоянное окно **«Карточка матча»** `hwnd_postgame` (`PostGameOverlayData`, `render_postgame_overlay`, кнопка `Закрыть ×`, не уведомление-тост) |
| [`src/ui/mod.rs`](./src/ui/mod.rs) | Синхронизация `sync_post_game_overlay` и `HotkeyEvent::DismissPostGame` / `TestPostGameCard`, кнопка «Аегис слит» (`ConsumeAegis`), передача событий `console.log`, блоки «Приоритет фокуса за 3 секунды» и карточки нейтралок/чар во вкладке «Матч», защита от траты на дорогой слот при Страже выкупа |
| [`src/audio/mod.rs`](./src/audio/mod.rs) | Поддержка озвучки новых реплик тренера (ТП на фонтане, отводы, Рошан/Аегис, Страж выкупа, нейтралки, разбор матча) |

### Итоговая проверка сборки и тестов (актуально)
- `cargo test --release --bin dotabuster`: **76 passed; 0 failed; 1 ignored** (`meta::tests::live_winhttp_fetches_opendota`).
- `cargo build --release --bin dotabuster` → обновлён `target\release\dotabuster.exe` / `target\release\DotaBooster.exe`.
