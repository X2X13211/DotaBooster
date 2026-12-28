# Полный перечень функциональных (невизуальных) изменений DotaBooster (`develop_branch_1`)

Документ подробно и по каждому файлу описывает все функциональные, логические, алгоритмические, системные, сетевые, CV- и аудио-изменения проекта относительно базового коммита ветки `develop_branch_1` (`60077b27`).
Полный сводный отчёт, включающий также визуальные доработки (темы, HUD-панель, оверлей драфта, вкладку «Аккаунт» и графические ассеты), см. в [`CHANGES_DETAILED.md`](./CHANGES_DETAILED.md).

---

## 1. Полный список изменённых и добавленных функциональных файлов

### Изменённые файлы кода и конфигурации
1. [`Cargo.toml`](./Cargo.toml) и [`Cargo.lock`](./Cargo.lock) — включена фича `"jpeg"` в крейте `image = "0.25"` для загрузки пользовательских JPEG-фотографий профиля без конвертации, синхронизирован `Cargo.lock`.
2. [`src/vision/wgc.rs`](./src/vision/wgc.rs) — добавлен отслеживатель живости WGC-сессии (`is_session_healthy`, `last_any_frame_at`), пересмотрены таймауты кэша ROI/полных кадров (`110ms` / `180ms`), cooldown уменьшен с `5s` до `500ms`, исправлен ложный сброс сессии при чисто-ROI тиках (`3000ms` порог по `last_any_frame_at`).
3. [`src/vision/mod.rs`](./src/vision/mod.rs) — оптимизирован горячий цикл миникарты (2-этапный coarse+fine ZNCC через `PreparedMinimapTmpl` + кэш `Arc<PreparedMinimapTmpl>`, `bench_minimap_hotpath_timings`), добавлен анти-телепорт фильтр (`accept_minimap_sighting_with_jump_guard` + очистка треков мёртвых врагов `dead_topbar_enemies`), снятие MIA-меток в момент появления на карте, 1-секундный интервал обновления (`confirmed_minimap_strip`), единое разрешение слотов панельки (`resolved_strip_slots`) и прямая выгрузка снимков статуса панельки (`TrackedEnemySnapshot`, `tracked_enemy_snapshots_from_strip`, `visible_enemy_cluster_uvs`).
4. [`src/gsi/types.rs`](./src/gsi/types.rs) — добавлен парсинг предметов в тайнике (`stash_items`, включён в `has_item_containing`) и точная метка времени прихода пакета (`received_at: Option<Instant>`).
5. [`src/gsi/server.rs`](./src/gsi/server.rs) — реализован механизм 1:1 синхронизации игровых часов с клиентом Dota 2: `SharedGsiState::clock_anchor`, `update_clock_anchor()` (ловит точный момент смены целой секунды с компенсацией `-45ms`) и `synced_clock_now()` (синхронизирует `state.map.clock_time` и `state.map.game_time` без опережения или отставания).
6. [`src/steam/mod.rs`](./src/steam/mod.rs) — добавлены атрибуты `#[allow(dead_code)]` на библиотечные поля и функции диагностики Steam/GSI (`SteamDiagnostics::steam_path`, `install_gsi_config_at_dota_dir`, `resolve_gsi_dir`) для сборки без предупреждений.
7. [`src/meta/mod.rs`](./src/meta/mod.rs) — уточнено форматирование чтения `match_id` при разборе `/api/live` в `lookup_live_match_rosters`.
8. [`src/coach/draft.rs`](./src/coach/draft.rs) — расширен пул `HERO_POOL` с 10 до **15 героев** на каждую роль (`role_pool_heroes`), добавлено калиброванное поле процента соответствия `DraftRecommendation::fit_pct: u8`, функция `score_to_fit_pct`, оффлайн-бонусы меты по ролям `offline_meta_role_bonus`, и новая функция [`recommend_draft_overlay_picks`](./src/coach/draft.rs), всегда возвращающая **минимум 5 героев** с убывающими процентами даже при скрытых пиках противника (**Bots / Turbo** — топ-5 мета на роль).
9. [`src/coach/build.rs`](./src/coach/build.rs) —
   - добавлены ситуативные сборки для всех 128 героев (`RoleBuildStages::situational_items`, `resolve_situational_items`, `hero_situational_signature`, `style_situational_fallback`);
   - добавлена проверка применимости Bottle (`hero_uses_bottle`: Viper, Huskar, OD и др. не получают Bottle) и фильтр применимости контр-слотов (`hero_accepts_counter`: `Silver Edge` не даётся Вайперу/кастерам и против Axe/Ursa, `MKB` не даётся кастерам вроде Зевса, `Shiva's Guard` не навязывается ловкачам-керри);
   - полностью переработаны стартовые закупы: в `resolve_role_build_stages` приоритет отдан профильному `sig_start` над однотипным усреднением OpenDota `od_start`, в `hero_role_signature` и `style_template_build` заменены шаблонные паки и фиктивный `ward_dispenser` на разнообразные стартовые комбинации (`Orb of Venom`, `Blight Stone`, `Wind Lace`, `Ring of Protection`, `Flask`, `Clarity`, `Enchanted Mango`, `Gauntlets`/`Slippers`/`Mantle`, `ward_sentry`, резерв под Bottle у темпо-мидеров), а `sanitize_starting_items` и `adapt_starting_pack_for_enemies` сохраняют уникальность старта и сужают принудительный `Magic Stick` до реальных спамеров линии.
10. [`src/coach/wards.rs`](./src/coach/wards.rs) —
    - добавлен учёт вардов в тайнике (`stash_items` → `"Забери Observer/Sentry Ward из тайника"`) и уже поставленных союзных вардов через `GsiMinimapObject` (`existing_friendly_wards_uv`) чтобы не дублировать споты;
    - введена строгая проверка коридора мида `is_strict_mid_spot(u, v)` (`0.40..=0.60`, `|(u+v)-1.0| <= 0.14`) — мидеру никогда не показываются варды для Топ/Бот/лесов;
    - добавлен углублённый метод `evaluate_with_smart_context(..., tracked_enemies)`: учитывает сторону пропавшего гангера/саппорта с панельки врагов (выбирает верхний или нижний подход к миду `(0.43, 0.46)` vs `(0.57, 0.54)`), проверяет невидимость/ночь/ограничение 16:00 (`clock <= 960` для мида без варда в сумке).
11. [`src/coach/mod.rs`](./src/coach/mod.rs) —
    - добавлен однократный без-спамовый триггер низкого HP (`low_hp_warned` / `press_bkb_warned` со сбросом только при `>= 65% HP` или смерти);
    - добавлен анализатор расхода маны и подсчёта зарядов первого скилла (`HeroManaStatus`, `evaluate_hero_mana_status`, `q_ability_mana_cost`, например для Viper `Poison Attack` 18/20/22/24 маны -> точный расчёт оставшихся выстрелов + просьба докупить мана-реген только для `Carry`/`Mid`);
    - добавлен метод `NotificationDispatch::collect_tactical_vision_alerts` (3 тактических оповещения):
      1. для `Mid` **строго до 6:00** (`285..360` сек, `clock < 360`) — предупреждение по данным с панельки врагов о саппорте/роамере (`is_enemy_support_key` включая Pos 4 `pudge`, `earthshaker`, `tiny`, `spirit_breaker`, `bounty_hunter`, `nyx_assassin`, `tusk`, `mirana`, `hoodwink`, `marci` или неизвестного героя с боковой линии), пропавшем ≥ 30с под руну;
      2. при входе вражеского саппорта на нашу сторону (`classify_our_jungle_or_triangle` — тройка/основной лес Radiant или Dire) — предупреждение о возможном варде;
      3. для `Support4`/`Support5` (с `4:00`) — идеальное окно смок-ганга при скоплении 3+ врагов на одном лайне (или 2+ при изолированном коре `is_enemy_carry_or_mid`) с названием цели.
12. [`src/audio/mod.rs`](./src/audio/mod.rs) —
    - удалена вся облачная логика Gemini API, оставлены полностью офлайн-голоса (`Gryaznulka`, `Altushka` xenia, `Anime` baya) + сохранение `VoicePrefsCfg` (`voice_config.json`);
    - переписан тайм-стретч `time_stretch_wsola` на классический Verhelst–Roelands WSOLA + `play_wav_async`/`stop_wav_playback`;
    - добавлены 4 не-Bottle клипа для рун воды (`assets/voice/{anime,altushka}/water_{soon,spawn}_nobottle.wav`, итого **38 клипов** в каждом пакете `define_voice_pack!`);
    - `resolve_embedded_clip` теперь возвращает `None` для всех новых динамических реплик с именами героев / числом выстрелов Q (`"под руну"`, `"поставил вард"`, `"в наш лес"`, `"в нашу тройку"`, `"разбей смок"`, `"мана-реген"`, `"первый скилл"`, `"мало маны"`), чтобы не проигрывался ошибочный `ItemTip`, а текст зачитывался вслух;
    - `WindowsTtsPipe` переведён на встроенный в Windows движок **WinRT `Windows.Media.SpeechSynthesis.SpeechSynthesizer`** (с откатом на `System.Speech`): женский голос `Microsoft Irina` (разные тембр/скорость для динамических реплик `Anime` и `Altushka`) и мужской `Microsoft Pavel` (`Gryaznulka`) с буферизацией WAV-потока в `System.Media.SoundPlayer` без временных файлов;
    - в `format_tts_line` добавлен полный словарь русской фонетики для **всех 128 героев Dota 2** (именительный и винительный падежи `"на <героя>"` / `"против <героя>"`).
13. [`src/ui/mod.rs`](./src/ui/mod.rs) —
    - интеграция синхронизации часов (`synced_clock_now()`), единого контекста врагов `collect_enemy_context`, связи `tracked_enemy_snapshots_from_strip` → `WardAdvisor::evaluate_with_smart_context` и `collect_tactical_vision_alerts`;
    - жёсткий фильтр мид-спотов в `sync_minimap_overlay` для `Role::Mid`;
    - добавление поля `sync_draft_overlay` (предзагрузка деталей/матчапов ролевого пула, отправка 5 рекомендаций в `hwnd_draft`, двусторонняя синхронизация `DraftToggleFavCard` и `hero_pool_prefs` между фоновым ядром и UI, процент `rec.fit_pct` во вкладке «Драфт»);
    - передача `HeroManaStatus` (`Q ×N`), `next_item_badge`, портрета героя и HP/MP % в `sync_in_game_hud`;
    - логика вкладки «Аккаунт» (`AccountProfileCfg`, выбор фото через `GetOpenFileNameW`), авто-предпрослушивание голоса (`voice_preview_due`) и переключение 5 тем приложения.
14. [`src/overlay/mod.rs`](./src/overlay/mod.rs) —
    - новое интерактивное окно оверлея драфта `hwnd_draft` (`DraftOverlayData`, `DraftOverlayHero`, `HotkeyEvent::DraftToggleFavCard`, `OverlayCmd::SetDraftData`, `draft_hit_id`, подавление `hwnd_menu` во время пика);
    - расширенная структура `OverlayHudSnapshot` (`hero_key`, `hero_level`, `role_label`, `hp_pct`, `mana_pct`, `mana_casts_badge`, `next_item_badge`, `hero_icon`, `visuals_equal`) и плавный 8-FPS цикл обновления `last_hud_pulse_redraw`;
    - защита окна `MenuOverlay` от мерцания/рассинхрона и обновление позиций.

### Новые функциональные аудио-ассеты
- [`assets/voice/anime/*.wav`](./assets/voice/anime/) (38 WAV, 24 kHz 16-bit mono PCM, включая новые `water_soon_nobottle.wav` и `water_spawn_nobottle.wav`)
- [`assets/voice/altushka/*.wav`](./assets/voice/altushka/) (38 WAV, 24 kHz 16-bit mono PCM, включая новые `water_soon_nobottle.wav` и `water_spawn_nobottle.wav`)

*(Визуальные, тематические и документационные файлы, вошедшие в ветку: [`src/ui/visuals.rs`](./src/ui/visuals.rs), [`assets/badges/badge_*.png`](./assets/badges/), [`README.md`](./README.md), [`AGENT_GUIDE.md`](./AGENT_GUIDE.md), [`CHANGES_DETAILED.md`](./CHANGES_DETAILED.md).)*

---

## 2. Детализация ключевых системных доработок после `60077b27`

### 2.1. Точная синхронизация игровых часов 1:1 и стаки-тайники в GSI
- **Проблема**: GSI шлёт JSON примерно раз в 0.5–1.0 секунду; между пакетами таймер в оверлее отставал на 1 секунду от Dota 2.
- **Решение (`src/gsi/server.rs`, `src/gsi/types.rs`)**:
  - `NormalizedGameState::received_at` фиксирует момент приёма каждого HTTP-пакета.
  - `SharedGsiState::update_clock_anchor` отслеживает целочисленный переход `clk == prev_clk + 1` (в том числе через ноль при горне) с поправкой на половину интервала опроса `-45ms` и блокирует опорную метку (`locked = true`).
  - `synced_clock_now` интерполирует текущую секунду матча `clock_time` и `game_time` (в пределах `[raw_clk, raw_clk + 1]`), не работая на паузе, в меню и в режиме симуляции.
- **Тайник (`stash_items`)**: `extract_items` теперь разбирает слоты `stash0..stash5` в `stash_items`, благодаря чему проверка купленных вардов/предметов (`has_item_containing`, `WardAdvisor`) видит вещи в тайнике на фонтане и не просит покупать дубликат.

### 2.2. Ускорение CV миникарты, анти-телепорт и мгновенная зачистка MIA
- **Оптимизация CPU (`src/vision/mod.rs`, `src/vision/wgc.rs`)**:
  - Шаблоны иконок миникарты предварительно компилируются в `PreparedMinimapTmpl` (`coarse_pts` + тонкие `pts`) и кэшируются; замер 5-матчевого бенчмарка `bench_minimap_hotpath_timings` в `release` держится в пределах **~61–102 ms** (`wards(0) = 0.20–0.31 ms`, `discover = 0.27–0.46 ms`).
  - WGC ROI-сессия (`is_session_healthy`) не обрывается при исключительно ROI-чтениях, а cooldown переподключения сокращён до 500 ms.
- **Защита от фантомных телепортов и мёртвых меток**:
  - `accept_minimap_sighting_with_jump_guard` отсеивает одиночные ложные совпадения на другом краю карты (требуется либо 2 согласованных обнаружения рядом, либо высокий порог совпадения красной рамки `>= 0.80`).
  - Живые/мёртвые герои топбара отслеживаются через `dead_topbar_enemies` (плюс `spectator_heroes` для наблюдателя); смерть героя или мгновенное появление на миникарте немедленно убирает маркер MIA с миникарты и переводит слот на панельке врагов.

### 2.3. Умные стартовые закупы и фильтрация сборок под героя
- **Разнообразие стартовых паков (`src/coach/build.rs`)**:
  - Ранее OpenDota `start_game_items` ставился выше сигнатурных сборок, а `adapt_starting_pack_for_enemies` форсировал `magic_stick` (200з) в самом начале списка почти против любого драфта — в результате почти все герои получали идентичный стартовый набор.
  - Теперь `resolve_role_build_stages` всегда опирается на профильный `sig_start`, для всех ролей/архетипов заданы уникальные старты без несуществующего на старте `ward_dispenser` (заменён на `ward_sentry`, `clarity`, `enchanted_mango`, `flask`, `wind_lace`, `ring_of_protection`, `orb_of_venom`, `blight_stone`), `sanitize_starting_items` оставляет ~170–220з под `Bottle` для мидовых спамеров рун (`Storm Spirit`, `Puck`, `QoP`, `Void Spirit`, `Ember Spirit`, `Zeus`, `Tinker`, `Leshrac`, `SF`, `Lina`, `Kunkka`, `Pangolier`, `Tiny`), а `adapt_starting_pack_for_enemies` ставит `Magic Stick` только против узкого списка реальных лайновых спамеров, не ломая уникальный старт героя.
- **Адекватность сборок и ситуативных слотов**:
  - `hero_uses_bottle` разрешает `Bottle` и связанные с ним рунные реплики только тем мидерам, кому он действительно нужен (`Storm` — да; `Viper` / `Huskar` / `OD` — нет).
  - `hero_accepts_counter` исключает бессмысленные контры: `Silver Edge` для Viper и кастеров или против Axe/Ursa, `MKB` для чистых магов (Zeus), `Shiva's Guard` для ловкачей-керри.
  - Добавлены 4 ситуативных слота (`situational_items`) для всех 128 героев с защитой от дублей компонентов (`maelstrom` при `mjollnir`/`gungir` и т.д.).

### 2.4. Внутриигровой драфтер + 5+ героев + фоллбэк на мету (Боты / Турбо)
- **`recommend_draft_overlay_picks` (`src/coach/draft.rs`)**:
  - Каждый кандидат получает процент соответствия `fit_pct` (строго убывающий порядок для топ-5: `#1 >= #2 >= #3 >= #4 >= #5`).
  - Когда пики врагов ещё не видны (**Turbo**, **Bots** или первый пик, `enemies.is_empty()`), система опирается на статистику OpenDota (`high_wr`, популярность) и оффлайн-бонусы тир-листов `offline_meta_role_bonus`, гарантируя выдачу ровно 5+ актуальных метовых героев выбранной роли за вычетом уже пикнутых, забаненных и скрытых.
- **Двусторонняя синхронизация (`src/ui/mod.rs`)**: клик по звёздочке или смена роли прямо в оверлее на экране выбора героя (`DraftToggleFavCard`, `MenuSelectRole`) в том же тике обновляет `HeroPoolPrefs`, сохраняет `hero_pool.json` и пересчитывает рекомендации, а также предзагружает матчапы OpenDota (`ensure_hero_details`) для пула выбранной роли.

### 2.5. Тактические оповещения, вард-анализ мида и 100% озвучка диктором
- **Прямая связь с панелькой врагов**: `tracked_enemy_snapshots_from_strip` гарантирует, что уведомления читают ровно тот же статус (`Visible` / `Missing(secs)` / `Unknown`), который игрок видит на панельке врагов над миникартой.
- **Мид до 6:00 (строго `< 360` сек)**: при пропадании вражеского саппорта/роамера с панельки на ≥ 30с в окно `4:45–5:59` мидер получает голосовое предупреждение о возможном ганге под руну; на `6:00` и позже (`clock >= 360`) триггер отключён.
- **Вход саппорта в наш лес/тройку**: `classify_our_jungle_or_triangle` определяет Radiant/Dire стороны по `team_name` и предупреждает о возможном вражеском варде в нашей тройке или основном лесу.
- **Смок-тайминг для саппортов**: начиная с 4:00 при появлении 3+ врагов на одном лайне (или 2+ с явной изоляцией вражеского кора далеко на другом краю карты) предлагает разбить смок и выйти на конкретного кора противника.
- **Без-спамовый контроль HP и счётчик маны/Q-выстрелов**: `low_hp_warned` предупреждает о ≤ 35% HP строго 1 раз; для мана-зависимых Керри/Мида считается точный остаток выстрелов/кастов 1-го скилла (для Viper `Poison Attack`: 18/20/22/24 маны) с подсказкой докупить мана-реген.
- **Умный вардинг (`WardAdvisor`)**: строгие границы мида `is_strict_mid_spot`, выбор стороны мида по MIA-флангу угроз с панельки врагов, учёт уже поставленных союзных вардов в `minimap_objects` и отключение лайновых вардов для мидера после 16:00 (если в инвентаре нет варда).
- **Голосовой движок (`src/audio/mod.rs`)**: клипы `water_*_nobottle.wav` для не-Bottle мидеров, передача всех динамических фраз (с именами всех 128 героев в русской фонетике и числом выстрелов) на WinRT `SpeechSynthesizer` (`Microsoft Irina` для `Anime`/`Altushka`, `Microsoft Pavel` для `Gryaznulka`), плавный тайм-стретч WSOLA.

---

## 3. Верификация и тесты (`cargo test --release`)

Финальный прогон `cargo test --release --bin dotabuster -- --nocapture` + `cargo build --release --bin dotabuster`:
- **0 предупреждений компилятора Rust**.
- **Всего 59 тестов: 58 passed; 0 failed; 1 ignored** (`meta::tests::live_winhttp_fetches_opendota` — живой сетевой smoke-тест OpenDota):
  - `vision` + `vision::ocr` — **16** (включая `anti_teleport_guard_and_dead_topbar_clear_mia`, синхронизацию `tracked_enemy_snapshots_from_strip`, `reappearing_on_lane_or_dying_clears_mia_markers_immediately`, `bench_minimap_hotpath_timings`);
  - `coach::build` — **12** (включая `starter_builds_are_diverse_across_archetypes_and_roles`, `counter_items_respect_hero_kit_and_no_bottle_mid_heroes`, `all_128_heroes_x_5_roles_valid_and_enemy_adaptive_starting_buy`);
  - `coach` — **9** (включая `low_hp_warns_only_once_and_viper_counts_q_shots`, `tactical_vision_alerts_fire_for_mid_mia_jungle_ward_and_support_smoke`);
  - `gsi::types` — **5**;
  - `coach::draft` — **4** (включая `draft_percentages_descend_and_overlay_always_returns_five_for_bots_or_turbo`);
  - `steam` — **4**;
  - `coach::wards` — **3** (включая строгий мид-коридор, MIA-фланг, тайник и союзные варды);
  - `meta` — **3** (2 + 1 `#[ignore]`);
  - `audio` — **2** (валидация 38×2 клипов `24 kHz`, маршрутизация динамических реплик в TTS и `wav_volume_and_wsola_speed_scaling_preserve_valid_riff`);
  - `overlay::win32_overlay` — **1** (`embeds_and_draws_db_avatar_in_dock_hud_and_board` — прогон 5 тем `AppTheme::ALL`, HUD, меню, оверлей драфта и доска).
- **Собранный бинарник**: `target\release\dotabuster.exe` / `target\release\DotaBooster.exe`.
