# Полный перечень функциональных (невизуальных) изменений DotaBooster (`develop_branch_1`)

Документ подробно и по каждому файлу описывает все функциональные, логические, алгоритмические, системные, сетевые, CV- и аудио-изменения проекта относительно базового коммита ветки `develop_branch_1` (`60077b27`).
Полный сводный отчёт, включающий также визуальные доработки (темы, HUD-панель, оверлей драфта, вкладку «Аккаунт» и графические ассеты), см. в [`CHANGES_DETAILED.md`](./CHANGES_DETAILED.md).

---

## 1. Полный список изменённых и добавленных функциональных файлов

### Изменённые файлы кода и конфигурации
1. [`Cargo.toml`](./Cargo.toml) и [`Cargo.lock`](./Cargo.lock) — включена фича `"jpeg"` в крейте `image = "0.25"` для загрузки пользовательских JPEG-фотографий профиля без конвертации, синхронизирован `Cargo.lock`.
2. [`assets/hero_talents.json`](./assets/hero_talents.json) — встроенная база по всем 128 героям Dota 2: активные скиллы (`Q/W/E/D/R`), порядок прокачки `order`, русские описания всех 4 тиров талантов (`10 / 15 / 20 / 25`, с точной привязкой Valve/Liquipedia `t[2i]` = Правый, `t[2i+1]` = Левый), ID OpenDota (`id`) и предзагруженные винрейты OpenDota для 26 героев.
2. [`src/vision/wgc.rs`](./src/vision/wgc.rs) — предпроверка запрета жёлтой рамки захвата до `StartCapture()` (`SetIsBorderRequired(false)` + `!IsBorderRequired()` → `border_blocked`), `Drop for WgcSessionState` + `release_session()` для освобождения DX11 swapchain после матча, а также отслеживатель живости WGC-сессии (`is_session_healthy`, `last_any_frame_at`, `110ms`/`180ms`, cooldown `500ms`).
3. [`src/vision/mod.rs`](./src/vision/mod.rs) — освобождение WGC вне матча (`PostGame` / меню / свёрнуто / `IsHungAppWindow(hwnd) != 0` via `release_wgc_session()`), `FALLBACK_CACHE` (`140ms`), 2-этапный coarse+fine ZNCC (`PreparedMinimapTmpl`), анти-телепорт фильтр (`accept_minimap_sighting_with_jump_guard` + `dead_topbar_enemies`), мгновенное снятие MIA-меток, 1с панелька и `TrackedEnemySnapshot` / `visible_enemy_cluster_uvs`.
4. [`src/gsi/types.rs`](./src/gsi/types.rs) — парсинг тайника (`stash_items`), разделение нейтрального артефакта `neutral_item` (`neutral0`) и чар нейтралки `neutral_enhancement` (`neutral1` / `item_enhancement_*`), а также метка `received_at: Option<Instant>`.
5. [`src/gsi/server.rs`](./src/gsi/server.rs) — 1:1 синхронизация часов (`clock_anchor`, `update_clock_anchor()` `-45ms`, `synced_clock_now()`) и мгновенный ответ `200 OK` клиенту Dota 2 до записи диагностического дампа `maybe_dump_gsi_latest`.
6. [`src/steam/mod.rs`](./src/steam/mod.rs) — отключение тяжёлых секций `"buildings" "0"` и `"couriers" "0"` в GSI `.cfg` (контроль через `scan_steam_environment`) и `#[allow(dead_code)]`.
7. [`src/meta/mod.rs`](./src/meta/mod.rs) — неблокирующий ленивый добор и дисковый кэш (`%LOCALAPPDATA%\DotaBooster\talents_cache\hero_{id}.json`) винрейтов талантов OpenDota Explorer (`ensure_hero_talent_winrates`), уточнение `match_id` в `/api/live` и `#[allow(dead_code)]` на `request_ability_icon_sync`.
8. [`src/coach/draft.rs`](./src/coach/draft.rs) — расширен пул `HERO_POOL` с 10 до **15 героев** на каждую роль (`role_pool_heroes`), добавлено калиброванное поле процента соответствия `DraftRecommendation::fit_pct: u8`, функция `score_to_fit_pct`, оффлайн-бонусы меты по ролям `offline_meta_role_bonus`, и новая функция [`recommend_draft_overlay_picks`](./src/coach/draft.rs), всегда возвращающая **минимум 5 героев** с убывающими процентами даже при скрытых пиках противника (**Bots / Turbo** — топ-5 мета на роль).
9. [`src/coach/build.rs`](./src/coach/build.rs) — переписаны карточки угроз `build_board_threat_cards_for_matchup` простым языком для новичков (без жаргона), добавлены ситуативные сборки для всех 128 героев, фильтры `hero_uses_bottle` / `hero_accepts_counter` и разнообразные старты под 600з с резервом под Bottle.
10. [`src/coach/wards.rs`](./src/coach/wards.rs) — запрет ранних/прегейм вардов до `MatchPhase::InProgress && clock >= 55` (окно мид ХГ продлено до `55..=94`), авто-снятие метки через 30с (`active_prompt_started_clock`) и напоминание раз в 2 мин (`last_prompt_clock`), локационный роуминг/лайнинг саппорта (`player_uv`), учёт `stash_items`, союзных вардов в `GsiMinimapObject` и строгий мид-коридор `is_strict_mid_spot`.
11. [`src/coach/mod.rs`](./src/coach/mod.rs) — добавлен движок скиллов/талантов 128 героев (`hero_talent_db`, `hero_talent_recommendation`, `suggest_skill_from_db`, `register_live_talent_stats`), мгновенный `SkillAdvisor` с `PreGame`-фонтана и на 10/15/20/25 талантах с винрейтом, исправлены стаки `:55/:53`, отключены лотосы с 15:00 (`clock >= 900`), убрано `"ОК"` из выкупа, смок строго при `>= 3` врагах + изолированном коре (`2-1-2` подавлено), однократный low-HP, счётчик выстрелов Q (Viper) и тактические алерты.
12. [`src/audio/mod.rs`](./src/audio/mod.rs) — офлайн-озвучка (`Gryaznulka`/`Altushka`/`Anime`), Verhelst–Roelands WSOLA + `play_wav_async`, 38×2 встроенных WAV + `water_*_nobottle.wav`, WinRT `SpeechSynthesizer` (`Irina`/`Pavel`), произнесение `:55/:53` для стаков и фонетика 128 героев.
13. [`src/ui/mod.rs`](./src/ui/mod.rs) — прокачка `PreGame | InProgress` с асинхронными иконками (`request_ability_icon`) и `ensure_hero_talent_winrates`, карточка талантов (`format_talent_board_card`), раздельный нейтрал/чары и скрытие HUD в `PostGame`; 1:1 часы, `collect_enemy_context`, 1с панелька врагов, оверлей драфта и темы.
14. [`src/overlay/mod.rs`](./src/overlay/mod.rs) — карточка `ТАЛАНТ (МАКС. ВИНРЕЙТ)` в доске `CoachBoardData`, расширенная пилюля скиллов (`436px`, 12 сек), переработанное меню ролей `hwnd_menu` (`356×62/158`, без подложки логотипа и лишних кнопок, 60-FPS анимация), оверлей драфта `hwnd_draft` и верхний HUD (`548×68`).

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

### 2.6. Стабильность захвата (без жёлтых рамок и вылета после матча), нейтралки, стаки, лотосы, выкуп и угрозы
- **Защита от жёлтой рамки WGC и вылета Dota 2 (`src/vision/wgc.rs`, `src/vision/mod.rs`, `src/gsi/server.rs`, `src/steam/mod.rs`)**:
  - Перед `StartCapture()` проверяются `SetIsBorderRequired(false)` и `!IsBorderRequired()`; если ОС не позволяет скрыть рамку, захват отменяется (`border_blocked = true`), чтобы на экране не появлялась жёлтая рамка.
  - Вне матча (`PostGame` / меню / свёрнуто / `IsHungAppWindow`) вызывается `release_wgc_session()`, закрывающий WGC-сессию и очищающий D3D11 staging-ресурсы (`Drop for WgcSessionState`), чтобы Dota 2 не закрывалась при завершении игры.
  - GSI-сервер отдаёт `200 OK` до записи диагностического дампа `maybe_dump_gsi_latest`; в `.cfg` отключены тяжёлые `"buildings" "0"` и `"couriers" "0"`.
- **Нейтралки, стаки, лотосы, выкуп и карточки угроз (`src/gsi/types.rs`, `src/coach/mod.rs`, `src/coach/build.rs`, `src/audio/mod.rs`)**:
  - Разделены `neutral_item` (`neutral0`) и `neutral_enhancement` (`neutral1` / `item_enhancement_*`), чтобы чары нейтралки не подменяли основной артефакт.
  - Первый стак рассчитывается на `:55` (`1:45..1:50`), все последующие — на `:53` (озвучено в TTS).
  - С 15:00 (`clock >= 900`) отключены таймеры и уведомления лотосов; из бейджа выкупа убрано `"ОК"`; карточки угроз переписаны понятным новичкам языком без жаргона.

### 2.7. Анти-фейк вардинг (без прегейма, 30с сброс, 2 мин интервал) и строгий смок (`src/coach/wards.rs`, `src/coach/mod.rs`)
- `WardAdvisor::evaluate_with_smart_context` работает только при `MatchPhase::InProgress && clock >= 55` (никаких вардов до начала лайнинга и на стартовых рунах); окно мид-ХГ расширено на `55..=94`; саппорт до `4:00` остаётся на домашней линии, затем выбирает ближайшие споты от `player_uv`.
- Если вард не поставлен в течение **30 секунд**, метка снимается с миникарты (`active_prompt_started_clock`), а повторное напоминание срабатывает не чаще **1 раза в 2 минуты** (`last_prompt_clock`).
- Смок-тайминг саппортов срабатывает только при стяжке `>= 3` врагов на одном лайне и изолированном Мидере/Керри (`2-1-2` игнорируется).

### 2.8. Мгновенная прокачка скиллов с фонтана и таланты с винрейтами 128 героев (`assets/hero_talents.json`, `src/coach/mod.rs`, `src/meta/mod.rs`, `src/ui/mod.rs`)
- `SkillAdvisor::evaluate` запущен в `MatchPhase::PreGame | MatchPhase::InProgress` без синхронной блокировки (`request_ability_icon` + предзагрузка скиллов + повторный показ при выходе с фонтана `clock >= -55`), срабатывая сразу при спавне и на каждом уровне.
- В `assets/hero_talents.json` собраны скиллы, порядок прокачки, русские тексты 4 тиров талантов (`10 / 15 / 20 / 25`, Valve/Liquipedia `t[2i]` = Правый / `t[2i+1]` = Левый), ID OpenDota и офлайн-винрейты для 26 героев; для остальных `MetaService::ensure_hero_talent_winrates` лениво подгружает и кэширует винрейты в `%LOCALAPPDATA%\DotaBooster\talents_cache\hero_{id}.json`.

---

## 3. Верификация и тесты (`cargo test --release`)

Финальный прогон `cargo test --release --bin dotabuster` + `cargo build --release --bin dotabuster`:
- **0 новых предупреждений компилятора Rust** (1 предсуществующее dead_code в `src/vision/mod.rs`).
- **Всего 64 теста: 63 passed; 0 failed; 1 ignored** (`meta::tests::live_winhttp_fetches_opendota` — живой сетевой smoke-тест OpenDota):
  - `vision` + `vision::ocr` — **16** (включая `anti_teleport_guard_and_dead_topbar_clear_mia`, `tracked_enemy_snapshots_from_strip`, `reappearing_on_lane_or_dying_clears_mia_markers_immediately`, `bench_minimap_hotpath_timings`);
  - `coach::build` — **12** (включая `starter_builds_are_diverse_across_archetypes_and_roles`, `counter_items_respect_hero_kit_and_no_bottle_mid_heroes`, `all_128_heroes_x_5_roles_valid_and_enemy_adaptive_starting_buy`);
  - `coach` — **12** (включая `low_hp_warns_only_once_and_viper_counts_q_shots`, `tactical_vision_alerts_fire_for_mid_mia_jungle_ward_and_support_smoke`, `stack_timings_lotus_15m_cutoff_and_clean_buyback_label`, `all_128_heroes_have_skills_and_4_talent_tiers`, `instant_pregame_fountain_skill_up_and_talent_winrate_advice`);
  - `gsi::types` — **6** (`keeps_neutral_artifact_separate_from_enhancement` и др.);
  - `coach::draft` — **4** (`draft_percentages_descend_and_overlay_always_returns_five_for_bots_or_turbo` и др.);
  - `coach::wards` — **4** (строгий мид-коридор, запрет прегейм/ранних вардов до 0:55, локационный роуминг саппорта, 30с сброс и 2-мин напоминания, тайник и союзные варды);
  - `steam` — **4**;
  - `meta` — **3** (2 + 1 `#[ignore]`);
  - `audio` — **2** (валидация 38×2 клипов `24 kHz`, маршрутизация динамических реплик в TTS и `wav_volume_and_wsola_speed_scaling_preserve_valid_riff`);
  - `overlay::win32_overlay` — **1** (`embeds_and_draws_db_avatar_in_dock_hud_and_board` — 5 тем `AppTheme::ALL`, HUD, меню, оверлей драфта и доска).
- **Собранный бинарник**: `target\release\dotabuster.exe` / `target\release\DotaBooster.exe`.

---

## 4. Последующие доработки после коммита `b1d41c2b`

### 4.1. Изменённые файлы (список)
1. [`src/coach/mod.rs`](./src/coach/mod.rs) — отводы, фонтан ТП, `CombatTracker`, целостная мана, лимит `35:00`, Рошан 8–11 мин + ранний Аегис, Страж выкупа, подбор нейтралки/чар, расширенная аналитика `PostGameSummary`.
2. [`src/coach/build.rs`](./src/coach/build.rs) — стартовые сборки Dota2ProTracker, 3-секундный фокус-приоритет (`FocusTargetChip`, `build_focus_priority_advice_for`).
3. [`src/coach/draft.rs`](./src/coach/draft.rs) — командный шанс победы `ours_win_pct`, `ally_synergy_and_balance_bonus`, `compute_team_draft_winchance`.
4. [`src/coach/wards.rs`](./src/coach/wards.rs) — трекинг живых дружеских вардов `TrackedFriendlyWard` (`update_friendly_ward_timers`) и точное снятие при деварде.
5. [`src/vision/mod.rs`](./src/vision/mod.rs) — геометрия драфта `106×34` (~133 px шаг), отключение `scan_topbar_teams` в `Drafting`, защита миникарты от фантомов/1-кадровых MIA, парсер `console.log` для Рошана/Аегиса (`extract_combat_log_roshan_events`).
6. [`src/gsi/types.rs`](./src/gsi/types.rs) — `NormalizedDraft.player_team_is_radiant`, обработка `roshan_state` / `roshan_state_end_seconds`.
7. [`src/overlay/mod.rs`](./src/overlay/mod.rs) — центровка и таймеры вардов на миникарте `256×256`, затухание панелей в бою, `%` драфта команды, HUD-индикатор Стража выкупа, футер 3-сек. фокуса в `BuildWindowData`, постоянное окно «Карточка матча» (`hwnd_postgame`).
8. [`src/ui/mod.rs`](./src/ui/mod.rs) — интеграция фокуса, Стража выкупа, нейтралок/чар, `ConsumeAegis`, `DismissPostGame` и `TestPostGameCard` в `LiveCoachCore` и интерфейсе.
9. [`src/audio/mod.rs`](./src/audio/mod.rs) — реплики и проговаривание новых событий тренера.

### 4.2. Подробное описание изменений
- **Отводы, ТП и замесы (`src/coach/mod.rs`, `src/overlay/mod.rs`)**:
  - Тайминги отводов саппортов `:15` и `:45` привязываются к отпушенности линии (`evaluate_support_pull_equilibrium`), пропуская слишком раннее `0:15`, когда крипы ещё не дошли до вышки.
  - На фонтане при пустом слоте `tp_scroll` звучит одноразовое напоминание до выхода с базы.
  - `CombatTracker` отслеживает получение/нанесение урона в замесе с гистерезисом 4с и плавно снижает непрозрачность оверлея, чтобы не мешать кликать.
- **Стартовые закупы, Драфтер и фокус за 3 секунды (`src/coach/build.rs`, `src/coach/draft.rs`, `src/vision/mod.rs`, `src/gsi/types.rs`)**:
  - Стартовые паки обновлены с опорой на Dota2ProTracker.
  - Починен драфтер в All Pick: пересчитана область захвата верхних портретов `scan_draft_header_teams`, добавлен фоллбэк стороны команды `player_team_is_radiant`, а в `DraftAdvice` добавлены расчёт шанса победы пика команды `ours_win_pct` и синергия с союзниками.
  - В `FocusPriorityAdvice` добавлены структурированные цели `primary`/`avoid` с причинами («Сейв», «Ульт-канал», «Врывается», «Сбей каст», «Иглы со спины», «2-я жизнь») и ролевой корректировкой (`build_focus_priority_advice_for`); цель №1 выводится прямо внизу окна сборки за < 3 секунды и разовым алертом в мидгейме.
- **Мана, 35-я минута, Рошан/Аегис и фантомы миникарты (`src/coach/mod.rs`, `src/vision/mod.rs`, `src/ui/mod.rs`)**:
  - `evaluate_hero_mana_status` считает стоимость полного прокаста (`Q+W+E+R` + активные предметы) и дефицит/остаток комбо (исправлено `.then(|| ...)` вместо энергичного `.then_some` с делением на ноль).
  - После `35:00` (`clock >= 2100`) полностью отключаются оповещения «возможно, поставил вард» в тройке/лесу, а также таймеры и алерты «Рун усиления».
  - Исправлен таймер Рошана под современный патч (**8:00–11:00**, `480..=660с`), поддержана ранняя потеря Аегиса (через исчезновение `item_aegis` `< 292с`, GSI `events`, `console.log`, кнопку «Аегис слит»), сброс по `roshan_state == "alive"` и прямой показ «Рошан через M:SS» после слива.
  - На миникарте убраны ложные 1-кадровые враги (`minimap_discovered_enemies` требует `>= 3` попаданий; порог `0.72` / `+0.05`, `rgb_patch_std >= 20.0`), при уже известных 5 врагах новые герои не выдумываются, кластерный детектор требует `count >= 28`, а переход в MIA закрыт при `seen_hits < 2`.
- **Страж выкупа, Нейтралки/Чары и Постоянная Карточка матча (`src/coach/mod.rs`, `src/overlay/mod.rs`, `src/ui/mod.rs`)**:
  - **Страж выкупа (`BuybackStatus`)**: с 20:00 отслеживает запас золота после байбэка (`reserve_after_buyback < 260`), дефицит (`<= 380`), предупреждает при потере выкупа, подавляет тост покупки дорогого слота (кроме BKB) при риске потери выкупа и подсвечивает предупреждение в HUD/окне сборки.
  - **Нейтралка и чары (`evaluate_neutral_advisor`)**: подбирает артефакты и зачарование (`Mystical`, `Keen-Eyed`, `Tough`, `Vampiric/Alert`, `Greedy`, `Brawny`, `Quickened`) под героя, роль и пик врагов, выявляет устаревший тир и разово напоминает при открытии Т2–Т4.
  - **Карточка матча (`hwnd_postgame`)**: после окончания игры открывается отдельное постоянное окно с результатом, XPM, оценкой, 4 шкалами (`Фарм`, `Драки`, `Тайминги`, `Дисциплина`), бейджами, выводами и фокусом на следующий матч (без тост-уведомления; закрывается только по кнопке «Закрыть ×» или старту следующей игры).

### 4.3. Проверка (обновлено)
- `cargo test --release --bin dotabuster`: **76 passed; 0 failed; 1 ignored** (`meta::tests::live_winhttp_fetches_opendota`).
- `cargo build --release --bin dotabuster` → `target\release\dotabuster.exe` / `target\release\DotaBooster.exe`.
