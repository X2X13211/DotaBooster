# DotaBooster Web (`https://dotabooster.online`)

Веб-платформа, бэкенд авторизации, витрина с **Three.js 3D**, приём платежей через **ЮKassa API v3** и скрытая панель управления для настольного приложения **DotaBooster**.

> Автономный веб-сайт и сервер авторизации/оплаты вынесены в каталог `site/` (также доступны в корне отдельной ветки `site` для прямого деплоя на Amvera Cloud или любой Python VPS). Код Rust-приложения для Windows находится в `src/` / ветке `main` и `develop_branch_2`.

---

## Содержание
1. [Технологический стек и структура файлов](#1-технологический-стек-и-структура-файлов)
2. [Визуал и Three.js 3D-сцены](#2-визуал-и-threejs-3d-сцены)
3. [Авторизация, подписки и интеграция с ЮKassa](#3-авторизация-подписки-и-интеграция-с-юkassa)
4. [Схема базы данных SQLite](#4-схема-базы-данных-sqlite)
5. [Все маршруты API и страниц](#5-все-маршруты-api-и-страниц)
6. [Скрытая панель администратора (`/cp-7x2`) и SEO](#6-скрытая-панель-администратора-cp-7x2-и-seo)
7. [Деплой на Amvera Cloud](#7-деплой-на-amvera-cloud)
8. [Локальный запуск на Windows](#8-локальный-запуск-на-windows)

---

## 1. Технологический стек и структура файлов

- **Backend:** Python 3.12+, `FastAPI` (`>=0.115.0`), `Uvicorn` (`[standard]>=0.32.0`), `SQLite3`, `bcrypt` (`>=4.0.0`), `Pydantic` (`>=2.0.0`).
- **Frontend:** Vanilla HTML5 / CSS3 / ES Modules, **Three.js r170** (`static/vendor/three.module.min.js`).
- **Платежи:** прямые вызовы **ЮKassa API v3** (`https://api.yookassa.ru/v3/payments`) по HTTP Basic Auth + верификация статуса и webhook без сторонних SDK.

```text
.
├── app.py                   # Сервер FastAPI: авторизация, ЮKassa, админка, SEO, прокси GitHub Releases
├── amvera.yml               # Конфиг деплоя для Amvera Cloud (pip, /data, порт 8000)
├── requirements.txt         # Зависимости Python
├── Procfile                 # Конфиг запуска для PaaS-хостингов
├── start_site.bat           # Удобный локальный запуск на Windows (http://127.0.0.1:8000)
├── .gitignore               # Исключает users.db*, .env, __pycache__/
└── static/
    ├── index.html           # Главная страница витрины, FAQ и выбор подписки
    ├── checkout.html        # Страница оформления и подтверждения оплаты Pro через ЮKassa
    ├── admin.html           # Интерфейс панели администратора (/cp-7x2)
    ├── app.js               # Вкладки, глайдеры навигации/озвучки/месяцев, интерактивная миникарта, анимации прокрутки
    ├── checkout.js          # Промокоды, редирект в ЮKassa и авто-опрос статуса ?order=...
    ├── admin.js             # Логика админки: пользователи, подписки, промокоды
    ├── scene.js             # Фоновая 3D-сцена частиц Three.js (bg-canvas)
    ├── hero3d.js            # 3D-сцена героев на прозрачном холсте с картой глубины и кольцами арены
    ├── metrika-consent.js   # Баннер согласия на cookie + отложенное подключение Яндекс Метрики
    ├── styles.css           # Темы оформления (crimson/midnight/emerald/void/gold), верстка и анимации
    ├── db_avatar.png        # Логотип / favicon DotaBooster
    ├── vendor/
    │   └── three.module.min.js
    ├── audio/               # 18 предпрослушиваемых WAV-клипов озвучки (по 6 в anime/, altushka/, gryaznulka/)
    └── showcase/            # Иллюстрации витрины (hero_roster_cutout.png, hero_roster_depth.png, dota_minimap.png, скриншоты app_*.png, иконки)
```

---

## 2. Визуал и Three.js 3D-сцены

- **Прозрачный 3D-блок героев (`static/hero3d.js`):**
  - Вырезанный состав героев (`hero_roster_cutout.png`) без фона и внешней рамки выводится поверх WebGL-сцены с картой смещения (`hero_roster_depth.png`) на сетке `PlaneGeometry(..., 160, 120)`.
  - Шейдер вычисляет псевдонормали рельефа для мягкой контурной подсветки и реагирует на движение мыши (параллакс + плавное покачивание), а под ногами героев вращаются концентрические рунические 3D-кольца и пролетают 3D-искры.
  - Если WebGL недоступен, отображается запасной слой `#hero-3d-fallback`.
- **Фон сайта (`static/scene.js`):**
  - Полноэкранный `bg-canvas` с 150 летающими частицами в цветах активной темы (`--accent`, `--gold`) и импульсом ускорения при успешной операции (`window.__triggerSceneSuccessPulse()`).
- **Плавные элементы управления и анимации (`static/app.js`, `static/styles.css`):**
  - Единый скользящий индикатор `positionGlider` используется в шапке (`#nav-glider`), переключателе озвучки (`#voice-glider`) и переключателе срока подписки Pro (`#period-glider`: `1 мес`, `3 мес −17%`, `6 мес −33%`) без серой заливки фона при наведении.
  - Постепенное каскадное появление блоков при прокрутке (`IntersectionObserver`, `.reveal-block` → `.is-revealed`) для миникарты, карточек возможностей, примеров голосов, FAQ, тарифов и футера.
  - На витрине (главная и `/checkout`) уведомления об ошибках, приглашении от друга (`Приглашение от <user>`) и подтверждении платежа отображаются верхним вылетающим тостом (`.site-toast` / `#checkout-status`, `@keyframes toastDropTop`); ссылка «Назад к подпискам» расположена по центру под кнопкой `Оплатить`.

---

## 3. Авторизация, подписки и интеграция с ЮKassa

### Связка с настольным приложением (`DotaBooster.exe`)
- Приложение обращается к серверу по HTTPS (`https://dotabooster.online` по умолчанию, либо через переменную `DOTABOOSTER_AUTH_URL`).
- После входа по `POST /api/login` клиент получает `session_token` (срок `90` дней) и объект `subscription` (`tier`: `basic` / `pro`, `active`, `days_left`, `expires_at`, список `features`).
- При нажатии «Купить подписку» или «Оформить Pro →» открывается сайт с query-параметрами `?theme=...&source=app&account=...&email=...`, чтобы логин и почта автоматически подставлялись в форму оплаты без ручного ввода.

### Реферальная программа и защита от самореферала
- Пользователь в приложении получает личную HMAC-подписанную ссылку (`POST /api/referral/generate` формата `<username>-<20hex>` -> `https://dotabooster.online/?tab=pricing&ref=...`), дающую **+10 дней Pro** пригласившему после первой подтверждённой оплаты друга (`reward_days = 10` в таблице `referrals`).
- При переходе по ссылке `GET /api/referral/resolve` проверяет подпись и отображает сверху плавающее уведомление `Приглашение от <username>`.
- **Жёсткая защита от самореферала (`_is_self_referral_attempt`, `/api/checkout`, `_finalize_paid_order`):** владелец ссылки не может оплатить подписку с собственной реферальной меткой ни через веб-форму, ни напрямую через API — проверяются совпадение `username_norm` (без учёта регистра/пробелов), зарегистрированный `email_norm` владельца, `referral_code` и почта для чека `receipt_email`.

### Платёжный цикл ЮKassa
1. Пользователь выбирает срок подписки Pro (`1 мес — 299 ₽`, `3 мес — 747 ₽ (249 ₽/мес)`, `6 мес — 1 194 ₽ (199 ₽/мес)`), при необходимости применяет промокод (`DOTA10` −10%, `BOOST15` −15%, `PRO20` −20%) и вводит почту для чека.
2. `POST /api/checkout`:
   - Проверяет существование аккаунта и валидирует промокод.
   - Создаёт запись в `payment_orders` со статусом `pending` и уникальным `order_uuid`.
   - Отправляет запрос `POST https://api.yookassa.ru/v3/payments` (HTTP Basic Auth, заголовок `Idempotence-Key: order_uuid`, `capture: true`, `confirmation.type: "redirect"`, блок `receipt` 54-ФЗ с автоматическим фоллбэком без `receipt`, если касса 54-ФЗ не подключена).
   - Возвращает `confirmation_url` ЮKassa, куда браузер перенаправляет пользователя.
3. Подтверждение оплаты выполняется двумя независимыми способами (оба полностью идемпотентны через `_finalize_paid_order`):
   - **Возврат с ЮKassa** на `/checkout?order=...` — `checkout.js` опрашивает `GET /api/payments/status?order=...`, который сверяет платёж с ЮKassa `GET /v3/payments/{id}` и активирует подписку ровно один раз.
   - **Webhook ЮKassa** `POST /api/payments/yookassa/webhook` — сервер **никогда не доверяет телу уведомления на слово**, а повторно запрашивает реальный статус `GET /v3/payments/{id}` по API ЮKassa, сверяет сумму и валюту `RUB` и начисляет подписку атомарно (`WHERE status != 'succeeded'`).

---

## 4. Схема базы данных SQLite

Файл базы задаётся переменной `DB_PATH` (или `DOTABOOSTER_DB_PATH`, по умолчанию `users.db`). Все таблицы создаются автоматически при старте (`init_db()`):

| Таблица | Назначение |
|---|---|
| `users` | Логин (`username`, `username_norm`), почта (`email`, `email_norm`), `password_hash` (`bcrypt`), `is_admin`, `referral_code`, `referred_by`, `referral_rewarded`, `created_at` |
| `referrals` | Реферальные связи (`referrer_norm`, `referred_norm`, `referral_code`, `reward_days = 10`, `rewarded`, `rewarded_at`) |
| `subscriptions` | История выданных подписок (`months`, `days`, `amount_rub`, `method`: `yookassa`/`admin`/`direct`/`referral`, `receipt_email`, `promo_code`, `revoked`, `note`) |
| `payment_orders` | Платёжные заказы ЮKassa (`order_uuid`, `yookassa_payment_id`, `status`: `pending`/`succeeded`/`canceled`, `paid_at`) |
| `promo_codes` | Активные промокоды (`code`, `discount_pct`, `active`); при первом запуске создаются `DOTA10`, `BOOST15`, `PRO20` |
| `support_alerts` | Обращения поддержки и баг-репорты из приложения (`username`, `category`, `title`, `description`, сжатые `screenshots_json`, `status`: `new`/`in_progress`/`resolved`, сквозной `id` с `1`) |
| `client_sessions` | Токены автовхода десктопного клиента (TTL 90 суток, SHA-256) |
| `admin_sessions` | Сессионные cookie-токены админ-панели (TTL 24 часа, SHA-256) |
| `app_meta` | Служебные флаги инициализации и секрет HMAC рефералов (`promos_seeded`, `referral_hmac_secret`) |

---

## 5. Все маршруты API и страниц

### Страницы и SEO
- `GET /` — главная страница витрины (`index.html`)
- `GET /checkout` — страница оплаты (`checkout.html`)
- `GET /cp-7x2` — панель администратора (`admin.html`)
- `GET /robots.txt`, `GET /sitemap.xml` — правила индексации для поисковых роботов (`SITE_URL`)
- `GET /download`, `GET /api/latest-release` — редирект на последний `DotaBooster.exe` из GitHub Releases `X2X13211/DotaBooster_Releases`

### Клиентский API и оплата
- `GET /api/health` — проверка доступности сервиса (`{"status": "ok"}`)
- `GET /api/plans` — актуальная сетка тарифов и периодов
- `GET /api/promo?code=...&months=...` — расчёт скидки по промокоду
- `GET /api/subscription?username=...` — проверка статуса подписки
- `POST /api/register` — регистрация нового аккаунта
- `POST /api/login` — вход и выдача `session_token`
- `POST /api/session` — восстановление сессии по токену
- `POST /api/logout` — отзыв токена
- `POST /api/referral/generate` — выдача постоянной HMAC-подписанной реферальной ссылки по `session_token` приложения
- `GET /api/referral/resolve?ref=...&account=...&email=...` — валидация реферальной ссылки и проверка на самореферал для витрины/оплаты
- `POST /api/support/alerts`, `POST /api/support/my-alerts` — отправка баг-репортов со скриншотами и получение статусов обращений для приложения
- `POST /api/checkout` — создание платежа ЮKassa и выдача `confirmation_url` (с валидацией полей и блокировкой самореферала)
- `GET /api/payments/status?order=...` — проверка статуса заказа и активация подписки
- `POST /api/payments/yookassa/webhook` — приём уведомлений ЮKassa

### Админ-API (защищено cookie `db_admin_session`)
- `POST /api/admin/login`, `POST /api/admin/logout`, `GET /api/admin/me`
- `GET /api/admin/overview?q=...` — статистика, пользователи, подписки, промокоды и алерты поддержки
- `POST /api/admin/users`, `POST /api/admin/users/{username}/grant`, `POST /api/admin/users/{username}/revoke`, `POST /api/admin/users/{username}/role`, `POST /api/admin/users/{username}/password`, `DELETE /api/admin/users/{username}`
- `POST /api/admin/promos`, `POST /api/admin/promos/{code}/toggle`, `DELETE /api/admin/promos/{code}`
- `POST /api/admin/alerts/{alert_id}/status`, `DELETE /api/admin/alerts/{alert_id}` — смена статуса (`new` / `in_progress` / `resolved`) и удаление алертов поддержки

---

## 6. Скрытая панель администратора (`/cp-7x2`) и SEO

- Вход находится по непримечательному адресу **`https://dotabooster.online/cp-7x2`** (путь `/admin` отключён и возвращает `404`).
- При первой инициализации чистой БД создаётся администратор по умолчанию: логин `admin`, пароль `183564`.
- **Обязательно** смените пароль администратора сразу после первого входа на хостинге и никогда не добавляйте секретные ключи в репозиторий.
- В `/robots.txt` разрешена индексация главной `/` и закрыты `/cp-7x2`, `/checkout` и `/api/`.

---

## 7. Деплой на Amvera Cloud

1. Подключите эту ветку (`site`) к проекту в панели **Amvera** (или выгрузите файлы ветки в корень репозитория Amvera).
2. Параметры сборки и запуска уже описаны в [`amvera.yml`](amvera.yml) (или заполните поля вручную в интерфейсе):
   - **Окружение:** `python`, инструмент `pip` (`3.12`)
   - **`requirementsPath`:** `requirements.txt`
   - **`scriptName`:** оставить **пустым**
   - **`command`:** `python -m uvicorn app:app --host 0.0.0.0 --port 8000`
   - **`persistenceMount`:** `/data`
   - **`containerPort`:** `8000`
3. В разделе **Переменные окружения** на Amvera задайте:
   - `DB_PATH` = `/data/app.db`
   - `YOOKASSA_SHOP_ID` = `<ID магазина ЮKassa>`
   - `YOOKASSA_SECRET_KEY` = `<Секретный ключ ЮKassa>`
   - `SITE_URL` = `https://dotabooster.online`
   - `YOOKASSA_VAT_CODE` = `1` *(опционально: ставка НДС для 54-ФЗ чека, по умолчанию `1` — без НДС)*
4. В личном кабинете **ЮKassa → Интеграция → HTTP-уведомления** пропишите:
   - `https://dotabooster.online/api/payments/yookassa/webhook` (события: `payment.succeeded`, `payment.canceled`).

---

## 8. Локальный запуск на Windows

```powershell
pip install -r requirements.txt

# Для тестирования ЮKassa локально передайте ключи в сессию PowerShell:
# $env:YOOKASSA_SHOP_ID = "..."
# $env:YOOKASSA_SECRET_KEY = "..."

python -m uvicorn app:app --host 127.0.0.1 --port 8000
```

Или запустите [`start_site.bat`](start_site.bat). После запуска сайт доступен по адресу `http://127.0.0.1:8000`, админка — `http://127.0.0.1:8000/cp-7x2`.
