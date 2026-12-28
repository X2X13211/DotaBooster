# Полный перечень функциональных (невизуальных) изменений DotaBooster (`develop_branch_1`)

Документ подробно и простым языком описывает все функциональные, логические, алгоритмические, системные и аудио-изменения проекта относительно исходной ветки `develop_branch_1` (визуальная стилизация, цвета и декоративное оформление элементов намеренно вынесены за скобки).

---

## 1. Все файлы, затронутые по функционалу

### Новые функциональные файлы и ассеты распознавания
1. `src/vision/wgc.rs` — аппаратный захват окна Dota 2 через `Windows.Graphics.Capture` (D3D11 + WinRT), режим быстрого GPU ROI-захвата (`capture_dota_wgc_roi`, `CopySubresourceRegion` + `D3D11_BOX`) для копирования только нужной области (верхняя полоса драфта/топбара или квадрат миникарты) без захвата оверлеев.
2. `src/vision/ocr.rs` — фоновый persistent-воркер нативного Windows OCR (`Windows.Media.Ocr`, `en-US` + `ru`) с 2× увеличением вырезки таблицы счёта, нормализацией символов (`match_hero_in_ocr_line`), поддержкой `"Bex & Bogg"` / `"Io"` и защитой от ложных совпадений с клан-тегами из 2–3 букв (`[AM]`, `SF`).
3. `src/coach/wards.rs` — ролевая система подсказок по установке и покупке вардов (`WardAdvisor`).
4. `assets/portraits_atlas.png` и `assets/portraits_index.json` — встроенный в бинарник атлас на `183` портрета (`64×6588`, по `36px` на слот): все `128` героев плюс альтернативные облики Arcana, Persona и формы (в т.ч. `antimage`, `axe`, `crystal_maiden`, `drow_ranger`, `earthshaker`, `faceless_void`, `invoker`, `juggernaut`, `legion_commander`, `pudge`, `phantom_assassin`, `queenofpain`, `razor`, `rubick`, `skeleton_king`, `skywrath_mage`, `spectre`, `terrorblade`, `tidehunter`, `vengefulspirit`, `windrunner`, `wisp`, `zuus`, а также `bex`, `largo`, `ringmaster`, `kez`).
5. `build.rs` и `assets/app.rc` — сценарий сборки Windows-ресурсов через `rc.exe` для встраивания иконки в `.exe`.

### Изменённые функциональные файлы
6. `Cargo.toml` и `Cargo.lock` — подключены WinRT/D3D11/Capture-фичи крейта `windows = "0.58"` (`Graphics_Capture`, `Graphics_DirectX_Direct3D11`, `Win32_Graphics_Direct3D11`, `Win32_Graphics_Dxgi`, `Win32_System_WinRT*`) для WGC.
7. `src/main.rs` — подключён модуль `vision`, добавлены загрузка иконки окна (`load_app_icon`) и защита от повторного запуска копий программы (`SingleInstanceGuard` через именованный Windows-мьютекс).
8. `src/vision/mod.rs` — главный конвейер распознавания: встроенный 183-портретный атлас `embedded_atlas_templates`, WGC/WGC-ROI/PrintWindow/BitBlt-захват (`win32_capture::capture_dota_client_roi`), глобальная уникальность 10 слотов драфта/топбара, откалиброванная под 1080p геометрия топбара, фильтр мёртвых портретов по верхней 60% полосе, исправление залипания `gsi_allies` на фазе драфта, возврат табло (`confirmed_minimap_strip`) и маркеров последней точки (`confirmed_missing_markers`), вырезка неизвестных врагов с миникарты (`__mm_*`), масштабирование по `minimap_hero_size`, детектор вражеских вардов, чтение `console.log` и диагностический лог `vision_diag.log`.
9. `src/coach/heroes.rs` — добавлены актуальные герои (`bex`, `largo`, `ringmaster`, `kez`) и расширены алиасы для поиска/OCR (включая `"бекс бекс и богг bex & bogg"`).
10. `src/coach/build.rs` — логика стадий до и после выхода на фонтан (`MatchBuildStage`), 600g стартовый пак, советы по остатку стартового золота, пересчёт таймингов и порядка прогрессии слотов (`item_progression_order_rank`, `sort_od_items_by_timing`), исправления для `Storm Spirit`, `Void Spirit` (`Witch Blade`, `Echo Sabre`), покрытие 128 героев, отделение контр-слотов от базовой сборки и карточки угроз доски (`build_board_threat_cards_for_matchup`, включая приоритеты кражи/превращения для Рубика и Морфлинга).
11. `src/coach/draft.rs` — доработка 5v5 ролевого пула выбора героев (`recommended_draft_pool`) и автотест по 10 героям на каждую роль.
12. `src/coach/mod.rs` — ролевая политика вардинга (`RoleAlertPolicy`), `AlertCategory::Ward`, корректное отображение состояния и цены выкупа (`"До горна"`, `"Выкуп ОК · {cost}з"`, `"Выкуп КД ..."` без завышения суммы), симуляция 5v5-драфта.
13. `src/gsi/types.rs` — парсинг `minimap_objects`, `spectator_heroes`, `secondary_charges` (для совмещённого `item_ward_dispenser`) и `my_team_id()`.
14. `src/gsi/server.rs` — периодическое сохранение последнего сырого пакета GSI в `%LOCALAPPDATA%\DotaBuster\logs\gsi_latest.json` (`maybe_dump_gsi_latest`).
15. `src/steam/mod.rs` — чтение реальных пользовательских настроек миникарты Dota 2 из `user_convars.vcfg` (`DotaUserSettings`: левая/правая сторона, увеличенная миникарта, `dota_minimap_hero_size`, простые цвета, постоянные иконки) и тихое обновление устаревшего `gamestate_integration_dotabuster.cfg` (`refresh_outdated_gsi_cfg_if_needed`).
16. `src/meta/mod.rs` — 8-поточная предзагрузка портретов и иконок миникарты, загрузка живых таймингов предметов `/api/scenarios/itemTimings`, неблокирующий поиск составов из `/api/live` (`lookup_live_match_rosters`), оффлайн-цены предметов.
17. `src/audio/mod.rs` — диктор `VoiceNarrator::Anime` (SSML pitch/rate, `ru-RU` голос), аниме-реплики без ошибок, исправление Unicode-регистра кириллицы (`to_lowercase()`), расширенный словарь произношения предметов и героев в `format_tts_line`.
18. `src/overlay/mod.rs` — последовательная очередь уведомлений и озвучки (`toast_queue`), разрешение захвата оверлеев при демонстрации экрана и скриншотах, точная привязка клиентской области окна Dota 2, функциональные окна (`hwnd_build`, `hwnd_minimap`, `hwnd_menu`), динамический расчёт позиций панели сборки без перекрытия HUD и миникарты (`compute_build_window_layout`).
19. `src/ui/mod.rs` — отказ от ручного выбора вражеского драфта, автоматическая 5v5-агрегация (`combined_5v5`), прокидывание настроек миникарты `DotaUserSettings` в трекер, синхронизация табло и точек пропавших врагов, отключение голосовых тостов для ситуативных контр-предметов, интеграция меню выбора роли и доски тренера.

*(Сопутствующие ресурсные и README/визуальные файлы в репозитории: `README.md`, `Avatar.png`, `assets/db_avatar.png`, `assets/db_avatar.ico`, `src/ui/visuals.rs`.)*

---

## 2. Распознавание врагов, захват экрана и миникарта

### 2.1. Быстрый захват Dota 2 через Windows.Graphics.Capture (`src/vision/wgc.rs`, `src/vision/mod.rs`)
- Подключён D3D11/WinRT захват окна Dota 2 (`capture_dota_wgc`), работающий без захвата наших поверх-оконных оверлеев, с автоматическим откатом на `PrintWindow` / `BitBlt`.
- Реализован `capture_dota_wgc_roi` (`CopySubresourceRegion` + `D3D11_BOX`) и `win32_capture::capture_dota_client_roi`:
  - На драфте и в тиках топбара с видеокарты копируется только верхняя полоса экрана (`y = 0..92*s`), а в тиках миникарты — только квадрат `mrect`.
  - Полный кадр захватывается только когда одновременно открыта таблица `Tab` (OCR + табло счёта) или совпадают скан-окна.

### 2.2. Встроенный 183-портретный атлас Arcana/Persona и калибровка топбара (`src/vision/mod.rs`)
- `embedded_atlas_templates()` загружает встроенные `assets/portraits_atlas.png` и `assets/portraits_index.json` с первой миллисекунды запуска — без ожидания загрузки портретов из Steam CDN.
- Несколько вариантов портрета для одного героя (база + Arcana + Persona) делят общий `hero_idx` и не конкурируют друг с другом при расчёте отрыва (`margin`).
- **Калибровка под `1920×1080` и фильтр мёртвых слотов**:
  - Топбар-сканер (`scan_topbar_teams`) привязан к реальным координатам портретов `cx ± (106..412)*s` с шагом `~63*s`, шириной ядра `54*s`, высотой `32*s` и работает даже при 2+ мёртвых героях (`non_empty >= 2`).
  - Используются три среза шаблона `(0.04, 0.06, 0.92, 0.88)`, `(0.14, 0.08, 0.72, 0.78)`, `(0.10, 0.08, 0.80, 0.60)` и комбинированный порог `(score >= 0.56, margin >= 0.075)` или `(score >= 0.43, margin >= 0.10)`.
  - `is_dead_timer_portrait` дополнительно измеряет цветность верхней 60% полосы портрета (`upper_chroma < 9.5`): обесцвеченный портрет мёртвого героя надёжно отсеивается, даже если снизу горит зелёный ромб ультимейта или золотая рамка выкупа.
- **Глобальная уникальность 10 слотов (`assign_unique_ranked_slots`, `reconcile_topbar_slot_uniqueness`)**:
  - На каждом кадре все 10 слотов (5 союзников + 5 врагов) разрешаются жадно по убыванию уверенности, не позволяя одному герою занять два слота или попасть сразу в обе команды.

### 2.3. Tab Scoreboard OCR и консоль (`src/vision/ocr.rs`, `src/vision/mod.rs`)
- При удержании `Tab` запускается `scan_tab_scoreboard_ocr`: кроп таблицы счёта увеличивается в 2 раза, распознаётся нативным Windows OCR (`en-US` + `ru`) и сопоставляется с именами и русскими/английскими алиасами всех 128 героев (включая `Bex & Bogg`), игнорируя скины/Arcana.
- Дополнительно поддержан разбор `console.log` (`poll_console_log`) при запуске Dota 2 с `-condebug`.

### 2.4. Исправление залипания `gsi_allies`, возврат табло и точек пропавших (`src/vision/mod.rs`)
- **Очистка `gsi_allies`**: отключено чтение `minimap_objects` в `gsi_allies` на фазе `Drafting` (где спавнящиеся герои могли временно отдаваться на `team = 2`), добавлена немедленная очистка всех героев, которых живой GSI помечает как врагов (`team != my_team`), и жёсткое ограничение списка союзников до 5.
- **Враги из GSI `minimap_objects`**: вражеские герои из `minimap_objects` (`team != my_team`) в `PreGame`/`InProgress` теперь добавляются напрямую в `gsi_enemies` и блокируются в статических слотах.
- **Табло над миникартой (`confirmed_minimap_strip`)**: убрана скрывающая табло заглушка `if confirmed_slots.len() < 5`. Табло показывается сразу при наличии подтверждённых врагов (включая `strip_locked[idx]`) и дополняет оставшиеся до 5 колонок живыми вырезанными с миникарты красными кружками `__mm_*` (`unknown_minimap_tracks`), строго исключая союзников и не показывая ложный таймер MIA до горна (`clock_time < 0`).
- **Последняя точка пропавшего героя (`confirmed_missing_markers`)**:
  - Убрано отбрасывание одиночных обнаружений (достаточно `seen_hits >= 1`, окно удержания `<= 65` сек), добавлен фоллбэк иконки из `captured_minimap_icons`.
  - В маркеры на миникарте включены и ещё не опознанные по имени треки `unknown_minimap_tracks` (`__mm_*`), чтобы враги в Арканах/Персонах при уходе в туман войны также оставляли свою последнюю точку и таймер на карте.
  - В `VisionTracker::update` вызов `discover_enemies_on_minimap` сохраняет отслеживание несопоставленных красных кружков даже когда 5 врагов уже известны, а тяжёлый перебор 128 шаблонов (`run_full_sweep`) включается только после `clock_time >= 20`, если состав ещё не собран.

---

## 3. Интеграция со Steam, GSI, OpenDota и отладка

- **`src/steam/mod.rs`**:
  - `detect_dota_user_settings` и `parse_dota_user_convars` читают локальные/облачные конфиги `user_convars.vcfg` и автоматически передают в трекер реальные параметры игрока в Dota 2: сторону миникарты (`minimap_on_left`), большой размер (`minimap_large`), масштаб иконок (`dota_minimap_hero_size`), простые цвета (`minimap_simple_colors`) и отображение иконок (`minimap_icons_always`).
  - `refresh_outdated_gsi_cfg_if_needed` обновляет устаревший `gamestate_integration_dotabuster.cfg`.
- **`src/gsi/types.rs` и `src/gsi/server.rs`**:
  - Парсинг `minimap_objects`, `spectator_heroes`, `secondary_charges`, `my_team_id`.
  - Периодический дамп последнего сырого JSON от Dota 2 в `%LOCALAPPDATA%\DotaBuster\logs\gsi_latest.json` (`maybe_dump_gsi_latest`).
- **`src/meta/mod.rs`**:
  - `prewarm_all_hero_recognition_assets` в 8 потоков, загрузка `/api/scenarios/itemTimings?hero_id=...`, неблокирующий `lookup_live_match_rosters` через `/api/live`, оффлайн-словарь цен `fallback_item_cost`.
- **Одиночный запуск (`src/main.rs`)**: `SingleInstanceGuard` не даёт открыть вторую копию приложения поверх уже запущенной.

---

## 4. Вардинг, сборки, выкуп, очередь звука и озвучка

- **Вардинг по ролям (`src/coach/wards.rs`, `src/coach/mod.rs`)**: подсказки для мидера (`Role::Mid` — только мид/руны/мид-клифф) и саппортов (`Support4`/`Support5` — Observer желтым, Sentry синим), напоминание купить вард при отсутствии зарядов (учитывая `item_ward_dispenser` и `secondary_charges`) и автоудаление метки после постановки варда.
- **Детектор вражеских вардов (`src/vision/mod.rs`)**: `detect_stationary_enemy_wards`, фильтр базовых зон и тронов `is_inside_base_throne_zone`, начальная калибровка статичных структур карты до `-0:15` (`baseline_static_uvs`), подтверждение за `cand.hits >= 5` и показ метки на 6 секунд.
- **Сборки, тайминги, выкуп и 5v5-угрозы (`src/coach/build.rs`, `src/coach/mod.rs`, `src/coach/draft.rs`)**:
  - Стартовые предметы (`<= 600` золота) до выхода на фонтан, советы по остатку стартового золота (`evaluate_starting_gold_advice`), автоматическое переключение на основную сборку в отдельном окне (`compute_build_window_layout`, без перекрытия миникарты и HUD).
  - Расчёт примерного времени покупки, сортировка прогрессии слотов (`item_progression_order_rank`), сохранение `Echo Sabre` и `Witch Blade` на ранних таймингах (`Storm Spirit`, `Void Spirit` и др.), покрытие всех 128 героев.
  - Отделение контр-предметов от базовой сборки (без голосовых уведомлений, вывод в блок над сборкой и в Доску тренера), 5v5-карточки угроз и приоритеты способностей для Rubick (`rubick_steal_priority`) и Morphling (`morphling_donor_priority`).
  - Корректный статус и сумма выкупа без завышения (`"До горна"`, `"Выкуп ОК · {cost}з"`, `"Выкуп КД ..."`).
- **Озвучка и очередь уведомлений (`src/audio/mod.rs`, `src/overlay/mod.rs`)**:
  - Очередь `toast_queue` предотвращает наложение звуков при одновременных окнах.
  - Включена демонстрация оверлеев в Discord и на скриншотах; добавлено меню выбора роли поверх главного меню Dota 2 (`hwnd_menu`, `WS_EX_NOACTIVATE`).
  - Добавлен аниме-диктор `VoiceNarrator::Anime`, исправлен `to_lowercase()` для кириллицы, расширен словарь произношения предметов и героев (включая `Assault Cuirass`, `Scythe of Vyse`, `Gleipnir`, `Harpoon`, `Echo Sabre`, `Bloodthorn`, `Refresher`, `Underlord`, `Bex & Bogg`, `Largo`, `Kez`, `Ringmaster`).

---

## 5. Тестирование и сборка

Проверка на финальном состоянии кода (`cargo test --bin dotabuster`, `cargo build --release --bin dotabuster`):
- **Результат `cargo test --bin dotabuster`**: **48 passed; 0 failed; 1 ignored** (`meta::tests::live_winhttp_fetches_opendota` — сетевой smoke-тест).
- **Распределение всех 49 тестов по модулям**:
  - `src/vision/mod.rs` — **12** (атлас на 183 портрета, 10-слотовая дедупликация, отсев мёртвых портретов, замер масштаба миникарты, возврат табло и MIA-маркеров для подтверждённых и `__mm_*` треков, фильтрация `gsi_allies`, детектор вардов)
  - `src/coach/build.rs` — **8** (600g старт и остаток золота, переключение на фонтане, 5v5-контры, 128 героев, порядок прогрессии `Storm Spirit` и `Void Spirit`)
  - `src/coach/mod.rs` — **7** (тайминги патча, ролевые политики рун/лотоса, Рошан/Аегис, запрет ульты на 4/5 уровнях)
  - `src/gsi/types.rs` — **5** (парсинг драфта, меню, матча, Рошана/ивентов, `minimap_objects` и `spectator_heroes`)
  - `src/steam/mod.rs` — **4** (режим видео, параметры запуска GSI, Steam library folders, `parse_dota_user_convars`)
  - `src/coach/draft.rs` — **3** (пулы 10 героев по ролям, контрпики, избранные/скрытые)
  - `src/meta/mod.rs` — **3** (2 + 1 `#[ignore]` живой OpenDota check)
  - `src/overlay/mod.rs` — **3** (компоновка HUD, позиция окна сборки над инвентарём, встраивание `db_avatar`)
  - `src/coach/wards.rs` — **2** (мид-варды, саппорт-варды Observer/Sentry и очистка при установке)
  - `src/vision/ocr.rs` — **1** (английский/русский OCR, опечатки, `Bex & Bogg`, `Largo`, фильтр тегов `[AM]`/`SF`)
  - `src/audio/mod.rs` — **1** (проверка всех категорий реплик `VoiceNarrator::Anime`)
- **Релизный бинарник**: `target/release/dotabuster.exe` / `target/release/DotaBooster.exe`.
