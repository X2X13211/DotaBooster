# Полный детализированный журнал всех изменений (функционал + визуал + ассеты)

Этот документ фиксирует **абсолютно каждое изменение** в репозитории относительно базового состояния ветки [`develop_branch_1`](https://github.com/X2X13211/DotaBooster/tree/develop_branch_1) (коммит `60077b27`) — включая слияние визуального редизайна из `main` (`b53b9bac`) и все последующие доработки логики, компьютерного зрения, оверлеев, озвучки, сборок и тестов.

---

## Сводка по всем изменённым и добавленным файлам (101 файл)

| Статус | Путь | Область |
|---|---|---|
| Изменён | [`Cargo.toml`](./Cargo.toml), [`Cargo.lock`](./Cargo.lock) | Фича `"jpeg"` в крейте `image = "0.25"` для загрузки JPEG-аватарок профиля |
| Изменён | [`src/overlay/mod.rs`](./src/overlay/mod.rs) | Новый тематический верхний HUD (`548×68`), окно оверлея драфта `hwnd_draft` (`584×166`), увеличенное меню `hwnd_menu` (`304×54/132`), шейдинг градиентов/бликов `draw_themed_capsule`, адаптивные цвета тостов |
| Изменён | [`src/ui/visuals.rs`](./src/ui/visuals.rs) | 5 цветовых тем `AppTheme` (`CrimsonDark`, `MidnightBlue`, `EmeraldGrove`, `VoidAmethyst`, `ImmortalGold`), структура `ThemePalette`, процедурные SDF-карточки героев `hero_card_backdrop_mesh`, `AvatarFrame`, `NickBadge`, `BannerBackground`, 7 иконок бокового меню `SidebarIcon`, единая кнопка `sidebar_nav_pill`, `HERO_POOL_TILE_H = 150.0` |
| Изменён | [`src/ui/mod.rs`](./src/ui/mod.rs) | Тематизация приложения + селектор тем, вкладка «Аккаунт» + файловый пикер `GetOpenFileNameW`, блок «Ситуативные предметы», 1-секундное обновление панельки врагов, 1:1 синхронизация часов `synced_clock_now`, связка оверлея драфта `sync_draft_overlay` + `HeroPoolPrefs`, обновлённый `sync_in_game_hud` (`Q ×N`, HP/MP, портрет, следующий слот) и единый `collect_enemy_context` |
| Изменён | [`src/coach/mod.rs`](./src/coach/mod.rs) | Однократное предупреждение о низком HP (`low_hp_warned`), расчёт остатка выстрелов/кастов Q и мана-регена (`HeroManaStatus`, `evaluate_hero_mana_status`, Viper `Poison Attack`), 3 тактических алерта `collect_tactical_vision_alerts` (мид до 6:00 `285..360`, вход саппорта в лес/тройку, смок для саппортов), расширение Pos-4 саппортов (`is_enemy_support_key`) |
| Изменён | [`src/coach/build.rs`](./src/coach/build.rs) | Ситуативные предметы для 128 героев (`hero_situational_signature`), раздельные стартовые закупы по архетипам и ролям (приоритет `sig_start`, замена `ward_dispenser` на `ward_sentry`, резерв под Bottle для мидеров, сужение принудительного Stick в `adapt_starting_pack_for_enemies`), `hero_uses_bottle`, `hero_accepts_counter` |
| Изменён | [`src/coach/draft.rs`](./src/coach/draft.rs) | Пул 15 героев на роль, процент соответствия `fit_pct`, `score_to_fit_pct`, оффлайн-бонусы меты `offline_meta_role_bonus`, функция `recommend_draft_overlay_picks` (минимум 5 героев + топ-5 меты при скрытых пиках в Bots/Turbo) |
| Изменён | [`src/coach/wards.rs`](./src/coach/wards.rs) | Проверка `stash_items`, учёт союзных вардов `existing_friendly_wards_uv`, строгий коридор мида `is_strict_mid_spot`, умный анализ фланговых ганг-угроз `evaluate_with_smart_context`, лимит 16:00 для мида без варда в сумке |
| Изменён | [`src/vision/mod.rs`](./src/vision/mod.rs) | 2-этапный ZNCC (`PreparedMinimapTmpl`), `accept_minimap_sighting_with_jump_guard`, `dead_topbar_enemies`, немедленная очистка MIA, `resolved_strip_slots`, `TrackedEnemySnapshot`, `tracked_enemy_snapshots_from_strip`, `visible_enemy_cluster_uvs`, автотесты производительности и синхронизации с панелькой |
| Изменён | [`src/vision/wgc.rs`](./src/vision/wgc.rs) | `is_session_healthy`, `last_any_frame_at`, сокращение ROI/full таймаутов (`110/180 ms`), `cooldown_until = 500 ms` |
| Изменён | [`src/gsi/types.rs`](./src/gsi/types.rs) | Парсинг `stash_items` и метка приёма `received_at: Option<Instant>` |
| Изменён | [`src/gsi/server.rs`](./src/gsi/server.rs) | Опорная синхронизация секунд матча `clock_anchor`, `update_clock_anchor`, `synced_clock_now` |
| Изменён | [`src/audio/mod.rs`](./src/audio/mod.rs) | Офлайн-озвучка (удалён Gemini API), голоса `Gryaznulka`/`Altushka`/`Anime`, `VoicePrefsCfg`, Verhelst–Roelands WSOLA + `play_wav_async`, 38×2 встроенных WAV + `water_*_nobottle.wav`, `resolve_embedded_clip` (`None` для динамики), WinRT `SpeechSynthesizer` (`Irina`/`Pavel`) через `SoundPlayer`, русская фонетика 128 героев в `format_tts_line` |
| Изменён | [`src/steam/mod.rs`](./src/steam/mod.rs), [`src/meta/mod.rs`](./src/meta/mod.rs) | `#[allow(dead_code)]` для сборки с 0 warnings, форматирование `match_id` в `lookup_live_match_rosters` |
| Изменён | [`README.md`](./README.md), [`AGENT_GUIDE.md`](./AGENT_GUIDE.md), [`CHANGES_NON_VISUAL.md`](./CHANGES_NON_VISUAL.md) | Актуальная документация архитектуры, тем, аккаунта, WSOLA-аудио и полного списка изменений |
| Добавлен | [`CHANGES_DETAILED.md`](./CHANGES_DETAILED.md) | Данный подробный журнал всех изменений (включая визуал и микро-правки) |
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
- **Меню главного экрана (`hwnd_menu`) и тосты**:
  - Размеры меню обновлены до `304.0 × 54.0 / 132.0`, цветовая заливка полностью привязана к `AppTheme` (`set_theme`, `c32_rgba`, `lerp_rgba`, `mix_rgb3`).
  - Прогон `embeds_and_draws_db_avatar_in_dock_hud_and_board` в `src/overlay/mod.rs` тестирует рендер `Menu`, `Toast`, нового `HUD` и `Draft` оверлеев во всех 5 темах `AppTheme::ALL`.

### 3. Логика драфта, сборок, вардов и тактических уведомлений (`src/coach/*`)
- **Драфтер и проценты (`src/coach/draft.rs`)**: `HERO_POOL` увеличен до 15 героев на роль; введено поле `fit_pct` (монотонное убывание `#1 >= #2 >= ...`), `recommend_draft_overlay_picks` гарантирует 5+ героев на любую роль и автоматически переходит на топ-5 метовых героев в **Bots / Turbo** (по OpenDota винрейту/популярности + `offline_meta_role_bonus`).
- **Стартовые закупы и 5v5-сборка (`src/coach/build.rs`)**:
  - Исправлено однообразие стартовых паков: приоритет у профильных `sig_start`, убран несуществующий стартовый `ward_dispenser` в пользу реальных `ward_sentry`, `clarity`, `enchanted_mango`, `flask`, `wind_lace`, `ring_of_protection`, `orb_of_venom`, `blight_stone`; оставлен резерв золота ~170–220з под `Bottle` для мидеров-темповиков; в `adapt_starting_pack_for_enemies` сужен список триггеров обязательного стартового `Magic Stick`.
  - Фильтры `hero_uses_bottle` (убирает `Bottle` у Viper/Huskar/OD) и `hero_accepts_counter` (убирает `Silver Edge` у Viper/кастеров и против Axe/Ursa, `MKB` у кастеров, `Shiva` у ловкачей-керри); ситуативные слоты для 128 героев.
- **Умный вардинг (`src/coach/wards.rs`)**:
  - Учёт вардов в тайнике (`stash_items`) и союзных вардов в `GsiMinimapObject` (`existing_friendly_wards_uv`).
  - Жёсткое ограничение мидовых спотов `is_strict_mid_spot` (`0.40..=0.60`, `|(u+v)-1.0| <= 0.14`) — отсутствие посторонних линий у Мида.
  - Глубокий анализ `evaluate_with_smart_context(..., tracked_enemies)`: учёт MIA-стороны гангеров с панельки врагов (выбор верхнего или нижнего подхода мида), проверка невидимости, ночи и автоматическое прекращение лайновых советов мидеру после 16:00 без варда в сумке.
- **Тактические уведомления и анти-спам (`src/coach/mod.rs`)**:
  - `low_hp_warned` / `press_bkb_warned`: однократное срабатывание при HP ≤ 35% без повторов каждые 25с (сброс только при `>= 65%` или смерти).
  - `evaluate_hero_mana_status`: точный расчёт оставшихся выстрелов 1-го скилла (для Viper `Poison Attack`: 18/20/22/24) и просьба докупить мана-реген (только для `Carry`/`Mid`).
  - `collect_tactical_vision_alerts`:
    1. **Мид до 6:00 (`285..360` сек, строго `clock < 360`)**: предупреждение по данным панельки врагов при пропадании саппорта/роамера ≥ 30с о возможном выходе на мид под руну (расширенный пул поз-4 + фоллбэк боковой линии).
    2. **Вход вражеского саппорта в наш лес/тройку**: определение зон Radiant/Dire и предупреждение о возможном варде.
    3. **Смок для саппортов**: определение скопления 3+ врагов на одном лайне (или 2+ с изолированным кором) и рекомендация цели под ганг в смоке.

### 4. Компьютерное зрение, GSI и голосовой движок (`src/vision/*`, `src/gsi/*`, `src/audio/mod.rs`, `src/ui/mod.rs`)
- **CV и синхронизация панельки (`src/vision/mod.rs`, `wgc.rs`, `src/ui/mod.rs`)**:
  - Кэшированный 2-этапный ZNCC (`PreparedMinimapTmpl`), сохранение живости WGC ROI-сессии (`is_session_healthy`), анти-телепорт фильтр (`accept_minimap_sighting_with_jump_guard`), фильтр мёртвых врагов (`dead_topbar_enemies`), мгновенное снятие меток пропажи при появлении и частота обновления 1 раз в секунду.
  - Единый источник слотов `resolved_strip_slots` и `tracked_enemy_snapshots_from_strip`: уведомления используют строго тот же статус видимости/MIA, что и панелька врагов над миникартой.
- **1:1 часы в GSI (`src/gsi/types.rs`, `server.rs`)**: `received_at`, `stash_items`, `clock_anchor`, `update_clock_anchor` (-45ms), `synced_clock_now`.
- **Аудио и диктор (`src/audio/mod.rs`, `assets/voice/*`)**:
  - 38×2 встроенных 24kHz PCM WAV-клипа (`anime` + `altushka`), включая 4 клипа без упоминания Bottle для рун воды (`water_{soon,spawn}_nobottle.wav`).
  - Классический Verhelst–Roelands WSOLA + `play_wav_async`/`stop_wav_playback`.
  - Для всех новых динамических реплик (имя вражеского героя, точное число выстрелов/кастов Q, лес/тройка, смок-цель) `resolve_embedded_clip` возвращает `None`, направляя текст в обновлённый движок **WinRT `SpeechSynthesizer`** (`Microsoft Irina` для `Anime`/`Altushka` с разными `SpeakingRate`/`AudioPitch`, `Microsoft Pavel` для `Gryaznulka`), а `format_tts_line` транслитерирует в естественную русскую фонетику всех 128 героев Dota 2.

---

## Итоговая проверка и релизная сборка
- `cargo test --release --bin dotabuster -- --nocapture`: **58 passed; 0 failed; 1 ignored** (`meta::tests::live_winhttp_fetches_opendota`), **0 предупреждений Rust**.
- `BENCH_RELEASE`: `5x_match_minimap=102.01ms wards(0)=0.31ms discover=0.46ms`.
- `cargo build --release --bin dotabuster` → собран и запущен `target\release\DotaBooster.exe`.
