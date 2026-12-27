# Полный перечень функциональных (невизуальных) изменений DotaBuster

Документ описывает все логические, архитектурные, алгоритмические, системные и аудио-изменения, внесённые в проект после клонирования ветки `develop_branch_1`. Визуальные доработки (цвета, геометрия карточек, иконки/логотипы, стилизация элементов UI в `src/ui/visuals.rs` и отрисовка графики в `src/overlay/mod.rs`) намеренно исключены.

---

## 1. Обзор затронутых и новых модулей

- **Новые модули**:
  - `src/vision/mod.rs` — компьютерное зрение по экрану Dota 2 (захват клиентской области, распознавание героев в топбаре / на миникарте / в таблице счёта / в таргете, трекинг пропавших с карты героев, детектор вражеских вардов).
  - `src/coach/wards.rs` — ролевая логика подсказок по установке и покупке вардов (`WardAdvisor`).
- **Модифицированные модули (невизуальная часть)**:
  - `src/main.rs` — подключение модуля `vision`.
  - `src/gsi/types.rs` — расширение парсера Dota 2 GSI (`spectator_heroes`, `minimap_objects`, `secondary_charges`, `my_team_id`).
  - `src/coach/mod.rs` — ролевая политика вардинга (`RoleAlertPolicy`), категория алертов `AlertCategory::Ward`, генерация 5v5-драфта в `MatchSimulator`.
  - `src/coach/build.rs` — логика стадий до/после появления на фонтане, 600g стартовый пак, советы по остатку стартового золота, пересчёт таймингов слотов, расширение на 128 героев, отделение базовой сборки от ситуативных контр-предметов и расширение 5v5-анализа угроз.
  - `src/audio/mod.rs` — диктор `VoiceNarrator::Anime`, SSML-конфигурация `ru-RU` голоса, транслитерация терминов/героев/предметов, фикс Unicode-регистра кириллицы, набор реплик по категориям.
  - `src/meta/mod.rs` — параллельная предзагрузка ассетов распознавания, кэш иконок миникарты (`hero_icons`), оффлайн-цены предметов и тест-инициализация.
  - `src/overlay/mod.rs` — очередь последовательных уведомлений и озвучки (`toast_queue`), разрешение захвата оверлеев в Discord и на скриншотах, точная привязка к клиентской области Dota 2, добавление функциональных каналов/окон (`hwnd_build`, `hwnd_minimap`, `hwnd_menu`) и событий `HotkeyEvent`.
  - `src/ui/mod.rs` — отключение ручного выбора драфта, автоматическая 5v5-агрегация (`combined_5v5`), отключение голоса/тостов для реактивных контр-предметов, синхронизация стартового золота, вардов, панели врагов и роли в главном меню игры.

---

## 2. Распознавание героев (CV + GSI) и отказ от ручного драфта

### 2.1. Расширение GSI (`src/gsi/types.rs`)
- Добавлены структуры `GsiMinimapObject` (`unitname`, `image`, `team`, `xpos`, `ypos`) и `GsiSpectatorHero` (`team`, `hero`) и парсинг соответствующих секций (`minimap_objects`, `spectator_heroes`) в `NormalizedGameState`.
- В `GsiItem` добавлено поле `secondary_charges` для корректного чтения зарядов Sentry в совмещённом `item_ward_dispenser`.
- Добавлен метод `NormalizedGameState::my_team_id(&self) -> Option<i32>` (`radiant -> 2`, `dire -> 3`).

### 2.2. Отключение ручного выбора драфта (`src/ui/mod.rs`)
- Из логики приложения удалены структуры и состояния ручного ввода составов (`DraftPickTarget`, `manual_allies`, `manual_enemies`, пикер `hero_pick_pill`).
- Сбор союзников и противников унифицирован в `combined_5v5`, объединяющей данные GSI (`draft`, `spectator_heroes`, `minimap_objects`) и автодетект `VisionTracker` (`detected_allies`, `detected_enemies`).

### 2.3. Многометодный конвейер компьютерного зрения (`src/vision/mod.rs`)
В `VisionTracker` реализовано комбинированное определение героев без ручного ввода:
1. **Метод 1 — GSI**: чтение `spectator_heroes` и `minimap_objects`.
2. **Метод 2 — Топбар (`scan_topbar_teams`)**:
   - Ожидает готовности не менее `90%` (`ALL_HEROES.len() * 9 / 10`) предзагруженных портретов.
   - Сканирует выровненную 5-слотовую гребёнку (шаг слота `61.0..64.0 * s`).
   - Вырезает только верхнюю лицевую часть портретов (`0.12..0.88 x 0.05..0.71` и `0.19..0.81 x 0.06..0.68`), исключая нижние полосы HP/маны, индикаторы ультимейтов и таймеры смерти.
   - Отбраковывает пустые тёмные слоты (`rgb_patch_std < 11.5`) и накапливает уверенность через затухающие по времени голоса (`topbar_enemy_votes`, `topbar_ally_votes`).
3. **Метод 3 — Иконки миникарты (`discover_enemies_on_minimap`)**:
   - При неполном знании состава прогоняет пошаговое сопоставление по шаблонам `hero_icons` из `ALL_HEROES` (`16` героев за тик `260 мс`).
   - Требует порог корреляции `score >= 0.74` и подтверждение вражеского красного кольца вокруг иконки (`is_enemy_red_ring_on_minimap`: `red_votes >= 8 && red_votes >= green_votes + 5`).
4. **Метод 4 — Таргет и таблица счёта (`scan_scoreboard_and_target`)**:
   - Считывает портрет выбранного в цель вражеского юнита в нижней части экрана (`score >= 0.72`).
   - При открытой на `Tab` таблице счёта проверяет вертикальный стек из 5 вражеских строк и фиксирует состав при `>= 3` уверенных совпадениях (`score >= 0.72`).

### 2.4. Трекинг пропавших с карты героев (`src/vision/mod.rs`, `src/ui/mod.rs`)
- Структуры `EnemyPresenceStatus`, `EnemyPresenceEntry`, `MissingHeroMarker` и методы `enemy_presence_strip`, `missing_markers`:
  - Для каждого известного врага отслеживаются последние координаты `(u, v)` на миникарте и время последнего обнаружения.
  - При отсутствии героя на миникарте дольше `1500 мс` статус переключается в `Missing(secs)` с подсчётом секунд отсутствия.
  - Маркер последней известной позиции (`missing_markers`) удерживается до `75` секунд; запись в панели присутствия (`enemy_presence_strip`) сохраняется до `240` секунд.
- В `sync_minimap_overlay` (`src/ui/mod.rs`) список врагов всегда дополняется до 5 слотов с флагом `scanning: true` до тех пор, пока все 5 вражеских героев не зафиксированы.

---

## 3. Вардинг по ролям и детектор вражеских вардов

### 3.1. Ролевая логика `WardAdvisor` (`src/coach/wards.rs`, `src/coach/mod.rs`)
- В `RoleAlertPolicy` добавлены поля `mid_ward` и `support_ward`, в `AlertCategory` добавлена категория `Ward` (`"ВАРДЫ"`).
- **Мидер (`Role::Mid`)**: получает тайминги и точки исключительно для мид-гейминга (мид хайграунд Observer, водные руны на 2:00/4:00, руны усиления 6:00+ и девардинг мид-клиффа Sentry).
- **Саппорты (`Role::Support4`, `Role::Support5`)**: получают командные и линейные точки для `Observer Ward` и `Sentry Ward` (блок кемпов / девардинг клиффов).
- **Керри и оффлейн (`Role::Carry`, `Role::Offlane`)**: активные точки вардов очищаются.
- Подсчёт вардов в `count_ward_charges(state)` учитывает как отдельные `item_ward_observer` / `item_ward_sentry`, так и `item_ward_dispenser` (`charges` + `secondary_charges`).
- Если нужного варда нет в инвентаре, текст уведомления явно просит купить/взять вард в лавке; если вард есть — поставить в конкретную точку.
- **Автоочистка поставленного варда**: отслеживаются `prev_obs_charges` и `prev_sen_charges`. Когда количество зарядов Observer или Sentry уменьшается при живом герое (`state.hero.alive`), соответствующая точка добавляется в `completed_spots` и автоматически убирается из `active_spots`.

### 3.2. Детектор вражеских вардов и фильтрация ложных срабатываний (`src/vision/mod.rs`)
- Реализован поиск стационарных вражеских вардовых меток (`detect_stationary_enemy_wards`, `find_ward_like_clusters`, `trigger_enemy_ward`, `enemy_ward_markers`) с показом метки `ActiveEnemyWard` длительностью `6` секунд.
- Для устранения ложных срабатываний на тронах, фонтанах и башнях (включая старт матча) добавлены:
  - `is_inside_base_throne_zone(u, v)` — исключение обеих базовых зон (`(u < 0.35 && v > 0.65) || (u > 0.65 && v < 0.35)`).
  - Расширенный список координат статических структур карты (`STATIC_STRUCTURE_UVS`).
  - Фильтр геометрии кластера (`bw.abs_diff(bh) <= 5`).
  - Начальное обучение фоновой маски карты: первые кадры (`baseline_frames < 12 || clock_time < -15`) заносятся в `baseline_static_uvs` и игнорируются.
  - Порог подтверждения стационарности: требуется `cand.hits >= 5` подряд перед триггером метки.

---

## 4. Сборки, тайминги предметов, экономика старта и 5v5-контры (`src/coach/build.rs`, `src/ui/mod.rs`)

### 4.1. Строгое разделение стартового закупа и основной сборки
- В `MatchBuildStage::from_state` добавлен флаг `spawned_on_fountain = hero_level >= 1 && matches!(phase, MatchPhase::PreGame | MatchPhase::InProgress)`:
  - До появления героя на фонтане активна стадия `Start` — функция не подмешивает основные предметы из `Early` (`base_early.first()` удалён из стартового списка), оставляя только начальные предметы.
  - Функция `fit_600g_starting_pack` ограничивает стартовый набор бюджетом `<= 600` золота.
  - Сразу после появления на фонтане стадия переключается в `Early`, убирая стартовый пак и оставляя основную сборку для отдельного окна сборки (`sync_build_window`).

### 4.2. Рекомендации по остатку стартового золота
- Добавлена функция `evaluate_starting_gold_advice` (вызывается в `LiveCoachCore::dispatch_live_alerts` с одноразовым флагом `notified_start_gold`):
  - Срабатывает в стадии `PreGame` при `clock <= 15`, живом герое (`level > 0`) и остатке золота `50..=520`.
  - В зависимости от роли, дальности атаки, наличия `Magic Stick` против спам-героев, `Quelling Blade` у милишников, `Blood Grenade` / `Sentry` у саппортов или выхода в `Bottle` на миде советует, что лучше докупить до выхода или на что копить золото.

### 4.3. Тайминги предметов и покрытие всех 128 героев
- Добавлены расчёты ориентировочного времени сборки по ролям, стадиям и стоимости предметов (`estimate_stage_item_minute`, `estimate_live_item_minute`).
- Расширены сигнатуры и ролевые шаблоны (`hero_role_signature`, `style_template_build`) на весь каталог из 128 героев `ALL_HEROES`, что проверяется автотестом `all_128_heroes_have_consistent_role_builds_and_threats`.

### 4.4. Отделение основных слотов от контр-предметов и 5v5-угроз
- Из `analyze_live_build` убрана подмена `core_path` реактивными предметами: базовые слоты по стадиям остаются неизменными, а реактивные предметы выносятся в `situational` и структурированные советы `counter_advices` (с указанием `vs_hero` / `vs_label`, передаваемыми в `BuildCounterPin`).
- Расширен 5v5-анализатор угроз `evaluate_5v5_tactics` (категории `channel_combo_enemies`, `mana_silence_enemies`, `evasion`, `heal`, `passive`, `invis`, `illusion`, `elusive`, `phys_burst`, `target_ult`, `magic`) и генерация карточек угроз `build_board_threat_cards` для Доски тренера.
- В `LiveCoachCore::dispatch_live_alerts` (`src/ui/mod.rs`) полностью отключена отправка звуковых и всплывающих уведомлений о реактивных контр-предметах — они передаются только в интерфейс сборки над основными слотами.

---

## 5. Аудио, аниме-озвучка и последовательная очередь уведомлений (`src/audio/mod.rs`, `src/overlay/mod.rs`)

### 5.1. Исправление наложения звуков при одновременных окнах
- В `src/overlay/mod.rs` введена очередь уведомлений `toast_queue` (максимум 6 элементов, с проверкой дубликатов по `title`).
- Запуск звука `audio.notify(...)` перенесён в момент фактической активации окна тоста (`activate_toast`), поэтому при срабатывании нескольких триггеров одновременно следующий звук воспроизводится только после окончания `duration` предыдущего уведомления.

### 5.2. Аниме-озвучка и исправление TTS
- Добавлен вариант диктора `VoiceNarrator::Anime` (`pitch +20%` через SSML `<prosody pitch='...'>`, базовая скорость `+2` относительно настроек) наряду с `Vasiliy` (`-12%`) и `Irina` (`+0%`).
- В `WindowsTtsPipe::spawn` выбор голоса переведён на поиск установленных голосов локали `ru-RU` (`GetInstalledVoices([System.Globalization.CultureInfo]'ru-RU')`).
- В `format_tts_line`:
  - Исправлено сопоставление фраз: используется `raw_text.to_lowercase()` (до этого `to_ascii_lowercase()` не приводил кириллицу в нижний регистр).
  - Добавлена транслитерация англоязычных терминов, предметов и имён героев (`BKB`, `HP`, `MKB`, `Spirit Vessel`, `Observer Ward`, `Sentry Ward`, `Bottle`, ` з.` -> ` золота` и др.).
  - Добавлены юмористические реплики для `VoiceNarrator::Anime` по всем категориям (руны воды/усиления/богатства, лотос, мудрость, терзатель, рошан/аегис, стаки, варды, критическое HP, отсутствие TP, накопление на слот, стартовое золото, тест звука).

---

## 6. Системное поведение окон оверлея, захват экрана и интеграция с меню Dota 2 (`src/overlay/mod.rs`, `src/vision/mod.rs`, `src/ui/mod.rs`)

- **Захват оверлеев при демонстрации экрана и скриншотах**: удалены вызовы `SetWindowDisplayAffinity(..., WDA_EXCLUDEFROMCAPTURE)`, благодаря чему оверлеи видны на трансляции в Discord и на снимках экрана.
- **Точные координаты клиентской области Dota 2**: функции `target_viewport_rect()` (`src/overlay/mod.rs`) и `win32_capture::foreground_dota_viewport()` (`src/vision/mod.rs`) переведены на `GetClientRect` + `ClientToScreen` (с запасным откатом на `GetWindowRect`) для исключения рамок и заголовка окна.
- **Интерактивное окно выбора роли в главном меню Dota 2 (`hwnd_menu`)**:
  - Оверлей главного меню включается при `!in_match && is_dota_foreground()`.
  - Использует `WS_EX_NOACTIVATE`, `WM_NCHITTEST -> HTCLIENT` и `WM_MOUSEACTIVATE -> MA_NOACTIVATE`, обрабатывая клики (`MenuClick`) без потери фокуса клиентом Dota 2.
  - Синхронизирует выбор роли (`HotkeyEvent::MenuSelectRole` <-> `LiveCoachCore::pending_ui_role`) и быстрые действия (`MenuOpenApp`, `MenuStartSimMatch`, `MenuToggleBoard`).
- **Симулятор матча (`MatchSimulator::build_state` в `src/coach/mod.rs`)**: добавлена подстановка тестовых союзных и вражеских драфтов для автономной проверки 5v5-аналитики.

---

## 7. Производительность и оффлайн-резервирование (`src/meta/mod.rs`)

- Пул фоновых загрузчиков иконок `icon_tx` расширен до 8 рабочих потоков.
- Добавлена функция `prewarm_all_hero_recognition_assets`, запускающая в 8 потоков предзагрузку портретов (`heroes`) и затем миникартовых иконок (`hero_icons`) всех 128 героев при старте приложения.
- Добавлены неблокирующие методы чтения уже закэшированных текстур для CV (`request_hero_minimap_icon`, `cached_hero_minimap_icon_if_ready`, `cached_hero_portrait_if_ready`) и расширен справочник резервных цен предметов `fallback_item_cost`.

---

## 8. Тестирование и верификация сборки

По итогам всех изменений подтверждена сборка без предупреждений (`cargo check --bin dotabuster`, `cargo build --release --bin dotabuster`) и прогон модульных тестов (`cargo test --bin dotabuster`):

- **Общий результат `cargo test --bin dotabuster`**: **32 passed; 0 failed; 1 ignored** (`meta::tests::live_winhttp_fetches_opendota` помечен `#[ignore]` как сетевой тест), против 21 исходного теста по `AGENT_GUIDE.md`.
- **Распределение тестов по файлам (всего 33 теста)**:
  - `src/coach/mod.rs` — 7
  - `src/coach/build.rs` — 6 (включая `fountain_spawn_removes_starting_items_and_surfaces_counter_advice`, `starting_pack_fits_600_gold_and_gives_leftover_gold_advice`, `all_128_heroes_have_consistent_role_builds_and_threats`)
  - `src/gsi/types.rs` — 5 (включая `parses_minimap_and_spectator_heroes`)
  - `src/vision/mod.rs` — 4 (`tracks_gsi_minimap_missing_heroes_and_enemy_wards`, `detects_stationary_enemy_ward_cluster_excluding_towers_and_heroes`, `highground_static_structures_ignored_and_enemy_strip_states_work`, `matches_hero_icon_on_synthetic_minimap_and_detects_missing`)
  - `src/meta/mod.rs` — 3
  - `src/steam/mod.rs` — 3
  - `src/coach/wards.rs` — 2 (`mid_only_receives_mid_gaming_wards_and_prompts_purchase_when_missing`, `support_receives_sentry_and_observer_color_spots_and_clears_when_placed`)
  - `src/coach/draft.rs` — 2
  - `src/audio/mod.rs` — 1 (`anime_voice_lines_cover_all_categories_cleanly`)
- **Собранный бинарный файл**: `target/release/dotabuster.exe`.
