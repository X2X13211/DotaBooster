from __future__ import annotations

import base64
import contextlib
import json
import os
import re
import secrets
import sqlite3
import time
import urllib.error
import urllib.parse
import urllib.request
import uuid
from contextlib import asynccontextmanager
from pathlib import Path

import bcrypt
from fastapi import FastAPI, HTTPException, Request, Response, status
from fastapi.middleware.cors import CORSMiddleware
from fastapi.responses import FileResponse, PlainTextResponse, RedirectResponse
from fastapi.staticfiles import StaticFiles
from pydantic import BaseModel, Field

BASE_DIR = Path(__file__).resolve().parent
STATIC_DIR = BASE_DIR / "static"
DB_PATH = Path(
    os.environ.get("DB_PATH")
    or os.environ.get("DOTABOOSTER_DB_PATH")
    or (BASE_DIR / "users.db")
)
SITE_URL = (os.environ.get("SITE_URL") or "https://dotabooster.online").strip().rstrip("/")
YOOKASSA_API_URL = "https://api.yookassa.ru/v3"

GITHUB_RELEASES_REPO = "X2X13211/DotaBooster_Releases"
GITHUB_LATEST_RELEASE_API = f"https://api.github.com/repos/{GITHUB_RELEASES_REPO}/releases/latest"
GITHUB_LATEST_EXE_FALLBACK = f"https://github.com/{GITHUB_RELEASES_REPO}/releases/latest/download/DotaBooster.exe"

USERNAME_RE = re.compile(r"^[A-Za-z0-9_.-]{3,24}$")
EMAIL_RE = re.compile(r"^[^@\s]+@[^@\s]+\.[^@\s]+$")
PROMO_RE = re.compile(r"^[A-Z0-9_-]{3,24}$")
ADMIN_COOKIE_NAME = "db_admin_session"
ADMIN_SESSION_TTL = 86400
CLIENT_SESSION_TTL = 90 * 86400
_RELEASE_CACHE: dict = {"ts": 0.0, "data": None}

DEFAULT_PROMO_DISCOUNTS = {
    "DOTA10": 10,
    "BOOST15": 15,
    "PRO20": 20,
}


def get_conn() -> sqlite3.Connection:
    DB_PATH.parent.mkdir(parents=True, exist_ok=True)
    conn = sqlite3.connect(DB_PATH, check_same_thread=False)
    conn.row_factory = sqlite3.Row
    return conn


def init_db() -> None:
    now_ts = int(time.time())
    with contextlib.closing(get_conn()) as conn:
        with conn:
            conn.execute("PRAGMA foreign_keys = ON;")
            try:
                conn.execute("PRAGMA journal_mode = WAL;")
            except sqlite3.OperationalError:
                pass
            conn.execute(
                """
                CREATE TABLE IF NOT EXISTS users (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    username TEXT NOT NULL,
                    username_norm TEXT NOT NULL UNIQUE,
                    email TEXT,
                    email_norm TEXT,
                    password_hash TEXT NOT NULL,
                    is_admin INTEGER NOT NULL DEFAULT 0,
                    created_at INTEGER NOT NULL
                )
                """
            )
            cols = {
                row["name"]
                for row in conn.execute("PRAGMA table_info(users)").fetchall()
            }
            if "email" not in cols:
                conn.execute("ALTER TABLE users ADD COLUMN email TEXT")
            if "email_norm" not in cols:
                conn.execute("ALTER TABLE users ADD COLUMN email_norm TEXT")
            if "is_admin" not in cols:
                conn.execute("ALTER TABLE users ADD COLUMN is_admin INTEGER NOT NULL DEFAULT 0")
            conn.execute(
                """
                CREATE UNIQUE INDEX IF NOT EXISTS idx_users_email_norm
                ON users (email_norm)
                WHERE email_norm IS NOT NULL
                """
            )
            conn.execute(
                """
                CREATE TABLE IF NOT EXISTS subscriptions (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    username_norm TEXT NOT NULL,
                    months INTEGER NOT NULL,
                    amount_rub INTEGER NOT NULL,
                    method TEXT NOT NULL,
                    receipt_email TEXT,
                    promo_code TEXT,
                    revoked INTEGER NOT NULL DEFAULT 0,
                    note TEXT DEFAULT '',
                    created_at INTEGER NOT NULL
                )
                """
            )
            sub_cols = {
                row["name"]
                for row in conn.execute("PRAGMA table_info(subscriptions)").fetchall()
            }
            if "receipt_email" not in sub_cols:
                conn.execute("ALTER TABLE subscriptions ADD COLUMN receipt_email TEXT")
            if "promo_code" not in sub_cols:
                conn.execute("ALTER TABLE subscriptions ADD COLUMN promo_code TEXT")
            if "revoked" not in sub_cols:
                conn.execute("ALTER TABLE subscriptions ADD COLUMN revoked INTEGER NOT NULL DEFAULT 0")
            if "note" not in sub_cols:
                conn.execute("ALTER TABLE subscriptions ADD COLUMN note TEXT DEFAULT ''")

            conn.execute(
                """
                CREATE TABLE IF NOT EXISTS promo_codes (
                    code TEXT PRIMARY KEY,
                    discount_pct INTEGER NOT NULL,
                    active INTEGER NOT NULL DEFAULT 1,
                    created_at INTEGER NOT NULL
                )
                """
            )
            conn.execute(
                """
                CREATE TABLE IF NOT EXISTS admin_sessions (
                    token TEXT PRIMARY KEY,
                    username_norm TEXT NOT NULL,
                    created_at INTEGER NOT NULL,
                    expires_at INTEGER NOT NULL
                )
                """
            )
            conn.execute(
                """
                CREATE TABLE IF NOT EXISTS client_sessions (
                    token TEXT PRIMARY KEY,
                    username_norm TEXT NOT NULL,
                    created_at INTEGER NOT NULL,
                    expires_at INTEGER NOT NULL
                )
                """
            )
            conn.execute(
                """
                CREATE TABLE IF NOT EXISTS app_meta (
                    key TEXT PRIMARY KEY,
                    value TEXT NOT NULL
                )
                """
            )
            conn.execute(
                """
                CREATE TABLE IF NOT EXISTS payment_orders (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    order_uuid TEXT NOT NULL UNIQUE,
                    yookassa_payment_id TEXT UNIQUE,
                    username_norm TEXT NOT NULL,
                    months INTEGER NOT NULL,
                    amount_rub INTEGER NOT NULL,
                    receipt_email TEXT NOT NULL,
                    promo_code TEXT DEFAULT '',
                    status TEXT NOT NULL DEFAULT 'pending',
                    created_at INTEGER NOT NULL,
                    paid_at INTEGER DEFAULT 0
                )
                """
            )

            if (
                conn.execute(
                    "SELECT 1 FROM app_meta WHERE key = 'promos_seeded'"
                ).fetchone()
                is None
            ):
                for code, pct in DEFAULT_PROMO_DISCOUNTS.items():
                    conn.execute(
                        "INSERT OR IGNORE INTO promo_codes (code, discount_pct, active, created_at) VALUES (?, ?, 1, ?)",
                        (code, pct, now_ts),
                    )
                conn.execute(
                    "INSERT OR REPLACE INTO app_meta (key, value) VALUES ('promos_seeded', '1')"
                )

            admin_row = conn.execute(
                "SELECT id FROM users WHERE username_norm = 'admin'"
            ).fetchone()
            if admin_row is None:
                pw_hash = bcrypt.hashpw(b"183564", bcrypt.gensalt()).decode("utf-8")
                conn.execute(
                    """
                    INSERT INTO users (username, username_norm, email, email_norm, password_hash, is_admin, created_at)
                    VALUES (?, ?, ?, ?, ?, 1, ?)
                    """,
                    ("admin", "admin", "admin@dotabooster.local", "admin@dotabooster.local", pw_hash, now_ts),
                )
            else:
                conn.execute(
                    "UPDATE users SET is_admin = 1 WHERE username_norm = 'admin'"
                )


@asynccontextmanager
async def lifespan(_app: FastAPI):
    init_db()
    yield


app = FastAPI(
    title="DotaBooster Auth",
    docs_url=None,
    redoc_url=None,
    openapi_url=None,
    lifespan=lifespan,
)

app.add_middleware(
    CORSMiddleware,
    allow_origins=["*"],
    allow_methods=["GET", "POST", "DELETE", "OPTIONS"],
    allow_headers=["*"],
)

app.mount("/static", StaticFiles(directory=str(STATIC_DIR)), name="static")


class RegisterCredentials(BaseModel):
    username: str = Field(..., min_length=1, max_length=64)
    email: str = Field(..., min_length=1, max_length=128)
    password: str = Field(..., min_length=1, max_length=128)


class LoginCredentials(BaseModel):
    username: str = Field(..., min_length=1, max_length=128)
    password: str = Field(..., min_length=1, max_length=128)


class SubscriptionStatus(BaseModel):
    tier: str = "basic"
    plan_name: str = "Базовый"
    active: bool = False
    days_left: int = 0
    expires_at: int = 0
    features: list[str] = Field(default_factory=list)


class AuthResponse(BaseModel):
    ok: bool
    username: str
    email: str = ""
    session_token: str = ""
    message: str
    subscription: SubscriptionStatus = Field(default_factory=SubscriptionStatus)


class SessionTokenRequest(BaseModel):
    token: str = Field(..., min_length=8, max_length=256)


def _validate_registration(username_raw: str, email_raw: str, password: str) -> tuple[str, str]:
    username = username_raw.strip()
    if not USERNAME_RE.fullmatch(username):
        raise HTTPException(
            status_code=status.HTTP_400_BAD_REQUEST,
            detail="Логин: 3–24 символа (латиница, цифры, _, ., -).",
        )
    email = email_raw.strip()
    if len(email) > 120 or not EMAIL_RE.fullmatch(email):
        raise HTTPException(
            status_code=status.HTTP_400_BAD_REQUEST,
            detail="Укажите корректную почту.",
        )
    if len(password) < 6 or len(password) > 64:
        raise HTTPException(
            status_code=status.HTTP_400_BAD_REQUEST,
            detail="Пароль должен содержать от 6 до 64 символов.",
        )
    return username, email


PRO_PERIOD_PRICING = {
    1: {"months": 1, "monthly": 299, "total": 299, "label": "1 месяц"},
    3: {"months": 3, "monthly": 249, "total": 747, "label": "3 месяца"},
    6: {"months": 6, "monthly": 199, "total": 1194, "label": "6 месяцев"},
}

BASIC_FEATURES = [
    "Таймеры рун, Рошана и Аегиса",
    "Базовая сборка предметов по стадиям",
    "Озвучка: Аниме, Альтушка и Грязнулька",
    "Пул «Мои герои» и 5 тем оформления",
]

PRO_FEATURES = [
    "Всё из тарифа Базовый",
    "Оверлей сборки над инвентарём и контр-слоты",
    "Распознавание врагов на карте и трекер вардов",
    "Доска тренера, прокачка скиллов, выкуп и вардинг",
    "Живые тайминги, рамки, фоны и значки профиля",
]


def _get_user_subscription(conn: sqlite3.Connection, username_norm: str) -> SubscriptionStatus:
    """Compute effective subscription status (Pro vs Basic) for a user."""
    now_ts = int(time.time())
    rows = conn.execute(
        "SELECT months, created_at FROM subscriptions WHERE username_norm = ? AND COALESCE(revoked, 0) = 0 ORDER BY id ASC",
        (username_norm,),
    ).fetchall()
    end_ts = 0
    for row in rows:
        created = int(row["created_at"] or 0)
        months = max(1, int(row["months"] or 1))
        start_from = max(end_ts, created)
        end_ts = start_from + months * 30 * 86400

    if end_ts > now_ts:
        days_left = max(1, (end_ts - now_ts + 86399) // 86400)
        return SubscriptionStatus(
            tier="pro",
            plan_name="DotaBooster Pro",
            active=True,
            days_left=days_left,
            expires_at=end_ts,
            features=list(PRO_FEATURES),
        )
    return SubscriptionStatus(
        tier="basic",
        plan_name="Базовый",
        active=False,
        days_left=0,
        expires_at=0,
        features=list(BASIC_FEATURES),
    )


def _resolve_promo(conn: sqlite3.Connection, code_raw: str, base_total: int) -> tuple[str, int, int]:
    """Validate an optional promo code against SQLite and return (normalized_code, discount_pct, final_total_rub)."""
    code = code_raw.strip().upper()
    if not code:
        return "", 0, base_total
    row = conn.execute(
        "SELECT discount_pct FROM promo_codes WHERE code = ? AND active = 1",
        (code,),
    ).fetchone()
    if row is None:
        raise HTTPException(
            status_code=status.HTTP_400_BAD_REQUEST,
            detail="Промокод не найден или больше не действует.",
        )
    discount_pct = int(row["discount_pct"])
    discounted = max(1, round(base_total * (100 - discount_pct) / 100))
    return code, discount_pct, discounted


class PromoCheckResponse(BaseModel):
    valid: bool
    code: str
    discount_pct: int
    total_rub: int


class CheckoutRequest(BaseModel):
    account: str = Field(..., min_length=1, max_length=128)
    receipt_email: str = Field(..., min_length=1, max_length=128)
    months: int = Field(..., ge=1, le=6)
    promo_code: str = Field(default="", max_length=32)
    source: str = Field(default="", max_length=32)
    theme: str = Field(default="", max_length=32)


class CheckoutResponse(BaseModel):
    ok: bool
    mode: str = "yookassa"
    order_uuid: str = ""
    payment_id: str = ""
    confirmation_url: str = ""
    paid: bool = False
    status: str = "pending"
    username: str
    months: int
    amount_rub: int
    receipt_email: str
    discount_pct: int
    message: str


def _public_base_url(request: Request) -> str:
    host = (request.url.hostname or "").lower()
    if host in {"127.0.0.1", "localhost"}:
        return str(request.base_url).rstrip("/")
    return SITE_URL


def _yookassa_credentials() -> tuple[str, str]:
    shop_id = os.environ.get("YOOKASSA_SHOP_ID", "").strip()
    secret_key = os.environ.get("YOOKASSA_SECRET_KEY", "").strip()
    return shop_id, secret_key


class _YooKassaApiError(Exception):
    def __init__(self, status_code: int, message: str, raw_body: str = ""):
        super().__init__(message)
        self.status_code = status_code
        self.message = message
        self.raw_body = raw_body


def _yookassa_request(
    method: str,
    path: str,
    payload: dict | None = None,
    idempotence_key: str | None = None,
) -> dict:
    shop_id, secret_key = _yookassa_credentials()
    if not shop_id or not secret_key:
        raise HTTPException(
            status_code=status.HTTP_503_SERVICE_UNAVAILABLE,
            detail="Оплата через ЮKassa не настроена: задайте YOOKASSA_SHOP_ID и YOOKASSA_SECRET_KEY в переменных среды.",
        )

    token = base64.b64encode(f"{shop_id}:{secret_key}".encode("utf-8")).decode("ascii")
    headers = {
        "Authorization": f"Basic {token}",
        "Accept": "application/json",
    }
    body_bytes = None
    if payload is not None:
        headers["Content-Type"] = "application/json"
        body_bytes = json.dumps(payload).encode("utf-8")
    if idempotence_key:
        headers["Idempotence-Key"] = idempotence_key

    req = urllib.request.Request(
        f"{YOOKASSA_API_URL}{path}",
        data=body_bytes,
        headers=headers,
        method=method.upper(),
    )
    try:
        with urllib.request.urlopen(req, timeout=15.0) as resp:
            return json.loads(resp.read().decode("utf-8"))
    except urllib.error.HTTPError as exc:
        raw = ""
        desc = f"Ошибка ЮKassa ({exc.code})."
        try:
            raw = exc.read().decode("utf-8", errors="ignore")
            parsed = json.loads(raw)
            if parsed.get("description"):
                desc = str(parsed["description"])
        except Exception:
            pass
        raise _YooKassaApiError(exc.code, desc, raw) from exc
    except (urllib.error.URLError, TimeoutError, OSError) as exc:
        raise HTTPException(
            status_code=status.HTTP_502_BAD_GATEWAY,
            detail="Не удалось связаться со шлюзом ЮKassa. Попробуйте чуть позже.",
        ) from exc


def _finalize_paid_order(
    conn: sqlite3.Connection, order_row: sqlite3.Row, payment_obj: dict
) -> bool:
    """Verify YooKassa payment object matches order amount and grant Pro subscription idempotently."""
    if str(payment_obj.get("status") or "").lower() != "succeeded" or not bool(
        payment_obj.get("paid")
    ):
        return False

    amt = payment_obj.get("amount") or {}
    if str(amt.get("currency") or "").upper() != "RUB":
        return False
    try:
        paid_rub = int(round(float(amt.get("value") or 0)))
    except (TypeError, ValueError):
        return False
    if paid_rub != int(order_row["amount_rub"]):
        return False

    now_ts = int(time.time())
    payment_id = str(payment_obj.get("id") or order_row["yookassa_payment_id"] or "")
    cur = conn.execute(
        """
        UPDATE payment_orders
        SET status = 'succeeded', paid_at = ?, yookassa_payment_id = COALESCE(NULLIF(?, ''), yookassa_payment_id)
        WHERE order_uuid = ? AND status != 'succeeded'
        """,
        (now_ts, payment_id, order_row["order_uuid"]),
    )
    if cur.rowcount == 1:
        conn.execute(
            """
            INSERT INTO subscriptions (username_norm, months, amount_rub, method, receipt_email, promo_code, revoked, note, created_at)
            VALUES (?, ?, ?, 'yookassa', ?, ?, 0, ?, ?)
            """,
            (
                order_row["username_norm"],
                int(order_row["months"]),
                int(order_row["amount_rub"]),
                order_row["receipt_email"],
                order_row["promo_code"] or "",
                f"YooKassa {payment_id}",
                now_ts,
            ),
        )
        return True
    return False


@app.get("/", include_in_schema=False)
async def serve_index() -> FileResponse:
    return FileResponse(STATIC_DIR / "index.html")


@app.get("/checkout", include_in_schema=False)
async def serve_checkout() -> FileResponse:
    return FileResponse(STATIC_DIR / "checkout.html")


@app.get("/cp-7x2", include_in_schema=False)
async def serve_admin() -> FileResponse:
    return FileResponse(STATIC_DIR / "admin.html")


@app.get("/robots.txt", include_in_schema=False)
async def serve_robots(request: Request) -> PlainTextResponse:
    base = _public_base_url(request)
    body = (
        "User-agent: *\n"
        "Allow: /\n"
        "Disallow: /cp-7x2\n"
        "Disallow: /checkout\n"
        "Disallow: /api/\n"
        f"Sitemap: {base}/sitemap.xml\n"
    )
    return PlainTextResponse(body, media_type="text/plain; charset=utf-8")


@app.get("/sitemap.xml", include_in_schema=False)
async def serve_sitemap(request: Request) -> Response:
    base = _public_base_url(request)
    xml = (
        '<?xml version="1.0" encoding="UTF-8"?>\n'
        '<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n'
        "  <url>\n"
        f"    <loc>{base}/</loc>\n"
        "    <changefreq>daily</changefreq>\n"
        "    <priority>1.0</priority>\n"
        "  </url>\n"
        "</urlset>\n"
    )
    return Response(content=xml, media_type="application/xml; charset=utf-8")


def _fetch_latest_github_release() -> dict | None:
    """Query GitHub Releases for the latest compiled DotaBooster.exe asset with short caching."""
    now = time.monotonic()
    cached = _RELEASE_CACHE.get("data")
    if cached is not None and (now - float(_RELEASE_CACHE.get("ts") or 0.0)) < 60.0:
        return cached
    req = urllib.request.Request(
        GITHUB_LATEST_RELEASE_API,
        headers={
            "Accept": "application/vnd.github+json",
            "User-Agent": "DotaBooster-Web/1.0",
        },
    )
    try:
        with urllib.request.urlopen(req, timeout=4.0) as resp:
            if resp.status != 200:
                return None
            payload = json.loads(resp.read().decode("utf-8"))
    except (urllib.error.URLError, TimeoutError, json.JSONDecodeError, OSError):
        return cached

    assets = payload.get("assets") or []
    exe_asset = next(
        (
            a
            for a in assets
            if str(a.get("name", "")).lower().endswith(".exe")
            and a.get("browser_download_url")
        ),
        None,
    )
    if exe_asset is None:
        return None
    info = {
        "ok": True,
        "version": str(payload.get("tag_name") or "").strip(),
        "asset_name": str(exe_asset.get("name") or "DotaBooster.exe"),
        "download_url": str(exe_asset.get("browser_download_url") or ""),
        "published_at": str(payload.get("published_at") or ""),
        "source": "github_releases",
    }
    _RELEASE_CACHE["ts"] = now
    _RELEASE_CACHE["data"] = info
    return info


@app.get("/api/latest-release")
async def get_latest_release() -> dict:
    info = _fetch_latest_github_release()
    if info is not None:
        return info
    exe_path = BASE_DIR.parent / "DotaBooster.exe"
    return {
        "ok": exe_path.is_file(),
        "version": "local",
        "asset_name": "DotaBooster.exe",
        "download_url": "/download" if exe_path.is_file() else GITHUB_LATEST_EXE_FALLBACK,
        "published_at": "",
        "source": "local" if exe_path.is_file() else "github_fallback",
    }


@app.get("/download", include_in_schema=False)
async def download_app():
    info = _fetch_latest_github_release()
    if info is not None and info.get("download_url"):
        return RedirectResponse(url=info["download_url"], status_code=status.HTTP_302_FOUND)
    exe_path = BASE_DIR.parent / "DotaBooster.exe"
    if not exe_path.is_file():
        return RedirectResponse(url=GITHUB_LATEST_EXE_FALLBACK, status_code=status.HTTP_302_FOUND)
    return FileResponse(
        exe_path,
        filename="DotaBooster.exe",
        media_type="application/octet-stream",
    )


@app.get("/api/health")
async def health() -> dict[str, str]:
    return {"status": "ok"}


@app.get("/api/promo", response_model=PromoCheckResponse)
async def check_promo(code: str = "", months: int = 1) -> PromoCheckResponse:
    init_db()
    period = PRO_PERIOD_PRICING.get(months)
    if period is None:
        raise HTTPException(
            status_code=status.HTTP_400_BAD_REQUEST,
            detail="Доступны периоды 1, 3 или 6 месяцев.",
        )
    if not code.strip():
        raise HTTPException(
            status_code=status.HTTP_400_BAD_REQUEST,
            detail="Введите промокод.",
        )
    with contextlib.closing(get_conn()) as conn:
        norm_code, discount_pct, final_total = _resolve_promo(conn, code, period["total"])
    return PromoCheckResponse(
        valid=True,
        code=norm_code,
        discount_pct=discount_pct,
        total_rub=final_total,
    )


@app.get("/api/subscription")
async def get_user_subscription(username: str = "") -> dict:
    init_db()
    ident = username.strip().lower()
    if not ident:
        raise HTTPException(
            status_code=status.HTTP_400_BAD_REQUEST,
            detail="Не указан аккаунт.",
        )
    with contextlib.closing(get_conn()) as conn:
        row = conn.execute(
            "SELECT username, username_norm FROM users WHERE username_norm = ? OR email_norm = ?",
            (ident, ident),
        ).fetchone()
        if row is None:
            raise HTTPException(
                status_code=status.HTTP_404_NOT_FOUND,
                detail="Пользователь не найден.",
            )
        sub = _get_user_subscription(conn, row["username_norm"])
    return {
        "ok": True,
        "username": row["username"],
        **sub.model_dump(),
    }


@app.get("/api/plans")
async def get_plans() -> list[dict]:
    return [
        {
            "id": "basic",
            "name": "Базовый",
            "price": "0 ₽",
            "period": "навсегда",
            "tag": "Старт",
            "summary": "Базовые таймеры и голосовой помощник.",
            "features": list(BASIC_FEATURES),
        },
        {
            "id": "pro",
            "name": "Pro",
            "tag": "Полный доступ",
            "featured": True,
            "summary": "Все функции оверлея, аналитика 5v5 и кастомизация профиля.",
            "periods": [
                {"months": 1, "label": "1 мес", "monthly": 299, "total": 299, "note": "Оплата за 1 месяц"},
                {"months": 3, "label": "3 мес", "monthly": 249, "total": 747, "note": "747 ₽ за 3 месяца (−17%)"},
                {"months": 6, "label": "6 мес", "monthly": 199, "total": 1194, "note": "1 194 ₽ за 6 месяцев (−33%)"},
            ],
            "features": list(PRO_FEATURES),
        },
    ]


@app.post("/api/register", response_model=AuthResponse, status_code=status.HTTP_201_CREATED)
async def register(payload: RegisterCredentials) -> AuthResponse:
    init_db()
    username, email = _validate_registration(payload.username, payload.email, payload.password)
    username_norm = username.lower()
    email_norm = email.lower()
    pw_hash = bcrypt.hashpw(payload.password.encode("utf-8"), bcrypt.gensalt()).decode("utf-8")
    now_ts = int(time.time())

    with contextlib.closing(get_conn()) as conn:
        with conn:
            existing_user = conn.execute(
                "SELECT 1 FROM users WHERE username_norm = ?",
                (username_norm,),
            ).fetchone()
            if existing_user is not None:
                raise HTTPException(
                    status_code=status.HTTP_409_CONFLICT,
                    detail="Пользователь с таким логином уже существует.",
                )
            existing_email = conn.execute(
                "SELECT 1 FROM users WHERE email_norm = ?",
                (email_norm,),
            ).fetchone()
            if existing_email is not None:
                raise HTTPException(
                    status_code=status.HTTP_409_CONFLICT,
                    detail="Эта почта уже зарегистрирована.",
                )
            conn.execute(
                """
                INSERT INTO users (username, username_norm, email, email_norm, password_hash, created_at)
                VALUES (?, ?, ?, ?, ?, ?)
                """,
                (username, username_norm, email, email_norm, pw_hash, now_ts),
            )

    return AuthResponse(
        ok=True,
        username=username,
        email=email,
        message="Аккаунт создан. Теперь войдите в DotaBooster.",
        subscription=SubscriptionStatus(
            tier="basic",
            plan_name="Базовый",
            active=False,
            days_left=0,
            expires_at=0,
            features=list(BASIC_FEATURES),
        ),
    )


@app.post("/api/login", response_model=AuthResponse)
async def login(payload: LoginCredentials) -> AuthResponse:
    init_db()
    identifier = payload.username.strip()
    if not identifier or not payload.password:
        raise HTTPException(
            status_code=status.HTTP_400_BAD_REQUEST,
            detail="Введите логин и пароль.",
        )
    ident_norm = identifier.lower()

    with contextlib.closing(get_conn()) as conn:
        row = conn.execute(
            "SELECT username, username_norm, COALESCE(email, '') AS email, password_hash FROM users WHERE username_norm = ? OR email_norm = ?",
            (ident_norm, ident_norm),
        ).fetchone()
        sub = (
            _get_user_subscription(conn, row["username_norm"])
            if row is not None
            else None
        )

    if row is None or sub is None:
        raise HTTPException(
            status_code=status.HTTP_401_UNAUTHORIZED,
            detail="Неверный логин или пароль.",
        )

    stored_hash = row["password_hash"].encode("utf-8")
    if not bcrypt.checkpw(payload.password.encode("utf-8"), stored_hash):
        raise HTTPException(
            status_code=status.HTTP_401_UNAUTHORIZED,
            detail="Неверный логин или пароль.",
        )

    now_ts = int(time.time())
    session_token = secrets.token_urlsafe(32)
    with contextlib.closing(get_conn()) as conn:
        with conn:
            conn.execute("DELETE FROM client_sessions WHERE expires_at <= ?", (now_ts,))
            conn.execute(
                "INSERT INTO client_sessions (token, username_norm, created_at, expires_at) VALUES (?, ?, ?, ?)",
                (session_token, row["username_norm"], now_ts, now_ts + CLIENT_SESSION_TTL),
            )

    return AuthResponse(
        ok=True,
        username=row["username"],
        email=row["email"],
        session_token=session_token,
        message="Вход выполнен.",
        subscription=sub,
    )


@app.post("/api/session", response_model=AuthResponse)
async def resume_client_session(payload: SessionTokenRequest) -> AuthResponse:
    init_db()
    tok = payload.token.strip()
    now_ts = int(time.time())
    with contextlib.closing(get_conn()) as conn:
        with conn:
            conn.execute("DELETE FROM client_sessions WHERE expires_at <= ?", (now_ts,))
        row = conn.execute(
            """
            SELECT u.username, u.username_norm, COALESCE(u.email, '') AS email
            FROM client_sessions s
            JOIN users u ON u.username_norm = s.username_norm
            WHERE s.token = ? AND s.expires_at > ?
            """,
            (tok, now_ts),
        ).fetchone()
        if row is None:
            raise HTTPException(
                status_code=status.HTTP_401_UNAUTHORIZED,
                detail="Сохранённая сессия истекла.",
            )
        sub = _get_user_subscription(conn, row["username_norm"])
    return AuthResponse(
        ok=True,
        username=row["username"],
        email=row["email"],
        session_token=tok,
        message="Сессия восстановлена.",
        subscription=sub,
    )


@app.post("/api/logout")
async def logout_client_session(payload: SessionTokenRequest) -> dict:
    init_db()
    tok = payload.token.strip()
    if tok:
        with contextlib.closing(get_conn()) as conn:
            with conn:
                conn.execute("DELETE FROM client_sessions WHERE token = ?", (tok,))
    return {"ok": True}


@app.post("/api/checkout", response_model=CheckoutResponse)
async def checkout(request: Request, payload: CheckoutRequest) -> CheckoutResponse:
    init_db()
    period = PRO_PERIOD_PRICING.get(payload.months)
    if period is None:
        raise HTTPException(
            status_code=status.HTTP_400_BAD_REQUEST,
            detail="Доступны периоды 1, 3 или 6 месяцев.",
        )

    ident = payload.account.strip()
    if not ident:
        raise HTTPException(
            status_code=status.HTTP_400_BAD_REQUEST,
            detail="Укажите логин или почту аккаунта DotaBooster.",
        )
    ident_norm = ident.lower()
    receipt_email = payload.receipt_email.strip()
    if len(receipt_email) > 120 or not EMAIL_RE.fullmatch(receipt_email):
        raise HTTPException(
            status_code=status.HTTP_400_BAD_REQUEST,
            detail="Укажите корректную почту для чека.",
        )

    shop_id, secret_key = _yookassa_credentials()
    if not shop_id or not secret_key:
        raise HTTPException(
            status_code=status.HTTP_503_SERVICE_UNAVAILABLE,
            detail="Оплата через ЮKassa не настроена на сервере.",
        )

    with contextlib.closing(get_conn()) as conn:
        promo_code, discount_pct, final_total = _resolve_promo(
            conn, payload.promo_code, period["total"]
        )
        row = conn.execute(
            "SELECT username, username_norm FROM users WHERE username_norm = ? OR email_norm = ?",
            (ident_norm, ident_norm),
        ).fetchone()
        if row is None:
            raise HTTPException(
                status_code=status.HTTP_404_NOT_FOUND,
                detail="Аккаунт с таким логином или почтой не найден.",
            )

        order_uuid = uuid.uuid4().hex
        now_ts = int(time.time())
        with conn:
            conn.execute(
                """
                INSERT INTO payment_orders (order_uuid, username_norm, months, amount_rub, receipt_email, promo_code, status, created_at)
                VALUES (?, ?, ?, ?, ?, ?, 'pending', ?)
                """,
                (
                    order_uuid,
                    row["username_norm"],
                    period["months"],
                    final_total,
                    receipt_email,
                    promo_code,
                    now_ts,
                ),
            )

    base = _public_base_url(request)
    return_params = {"order": order_uuid, "months": str(period["months"])}
    if payload.theme in {"crimson", "midnight", "emerald", "void", "gold"}:
        return_params["theme"] = payload.theme
    if payload.source == "app":
        return_params["source"] = "app"
        return_params["account"] = row["username"]
        return_params["email"] = receipt_email
    return_url = f"{base}/checkout?{urllib.parse.urlencode(return_params)}"

    try:
        vat_code = int(os.environ.get("YOOKASSA_VAT_CODE", "1"))
    except ValueError:
        vat_code = 1

    payment_body = {
        "amount": {"value": f"{final_total:.2f}", "currency": "RUB"},
        "capture": True,
        "confirmation": {"type": "redirect", "return_url": return_url},
        "description": f"DotaBooster Pro ({period['label']}) для {row['username']}",
        "receipt": {
            "customer": {"email": receipt_email},
            "items": [
                {
                    "description": f"Подписка DotaBooster Pro — {period['label']}",
                    "quantity": "1.00",
                    "amount": {"value": f"{final_total:.2f}", "currency": "RUB"},
                    "vat_code": vat_code,
                    "payment_mode": "full_payment",
                    "payment_subject": "service",
                }
            ],
        },
        "metadata": {
            "order_uuid": order_uuid,
            "username": row["username_norm"],
            "months": str(period["months"]),
        },
    }

    try:
        yk_resp = _yookassa_request(
            "POST",
            "/payments",
            payload=payment_body,
            idempotence_key=order_uuid,
        )
    except _YooKassaApiError as err:
        # If the YooKassa shop does not use 54-FZ online receipts, retry without receipt block
        if err.status_code == 400 and "receipt" in err.raw_body.lower():
            payment_body_no_receipt = {k: v for k, v in payment_body.items() if k != "receipt"}
            try:
                yk_resp = _yookassa_request(
                    "POST",
                    "/payments",
                    payload=payment_body_no_receipt,
                    idempotence_key=f"{order_uuid}-nr",
                )
            except _YooKassaApiError as err2:
                raise HTTPException(
                    status_code=status.HTTP_502_BAD_GATEWAY, detail=err2.message
                ) from err2
        else:
            raise HTTPException(
                status_code=status.HTTP_502_BAD_GATEWAY, detail=err.message
            ) from err

    payment_id = str(yk_resp.get("id") or "").strip()
    confirmation_url = str(
        ((yk_resp.get("confirmation") or {}).get("confirmation_url")) or ""
    ).strip()
    if not payment_id or not confirmation_url:
        raise HTTPException(
            status_code=status.HTTP_502_BAD_GATEWAY,
            detail="ЮKassa не вернула ссылку на оплату.",
        )

    with contextlib.closing(get_conn()) as conn:
        with conn:
            conn.execute(
                "UPDATE payment_orders SET yookassa_payment_id = ? WHERE order_uuid = ?",
                (payment_id, order_uuid),
            )

    return CheckoutResponse(
        ok=True,
        mode="yookassa",
        order_uuid=order_uuid,
        payment_id=payment_id,
        confirmation_url=confirmation_url,
        paid=False,
        status=str(yk_resp.get("status") or "pending"),
        username=row["username"],
        months=period["months"],
        amount_rub=final_total,
        receipt_email=receipt_email,
        discount_pct=discount_pct,
        message="Переходим на страницу оплаты ЮKassa...",
    )


@app.get("/api/payments/status")
async def get_payment_status(order: str = "") -> dict:
    init_db()
    order_uuid = order.strip()
    if not order_uuid:
        raise HTTPException(
            status_code=status.HTTP_400_BAD_REQUEST,
            detail="Не указан идентификатор заказа.",
        )

    with contextlib.closing(get_conn()) as conn:
        row = conn.execute(
            """
            SELECT p.*, COALESCE(u.username, p.username_norm) AS display_username
            FROM payment_orders p
            LEFT JOIN users u ON u.username_norm = p.username_norm
            WHERE p.order_uuid = ?
            """,
            (order_uuid,),
        ).fetchone()
        if row is None:
            raise HTTPException(
                status_code=status.HTTP_404_NOT_FOUND,
                detail="Заказ на оплату не найден.",
            )

        current_status = str(row["status"] or "pending")
        if current_status == "pending" and row["yookassa_payment_id"]:
            shop_id, secret_key = _yookassa_credentials()
            if shop_id and secret_key:
                try:
                    yk_obj = _yookassa_request(
                        "GET", f"/payments/{row['yookassa_payment_id']}"
                    )
                    yk_status = str(yk_obj.get("status") or "").lower()
                    if yk_status == "succeeded" and yk_obj.get("paid"):
                        with conn:
                            _finalize_paid_order(conn, row, yk_obj)
                        current_status = "succeeded"
                    elif yk_status == "canceled":
                        with conn:
                            conn.execute(
                                "UPDATE payment_orders SET status = 'canceled' WHERE order_uuid = ? AND status = 'pending'",
                                (order_uuid,),
                            )
                        current_status = "canceled"
                except (_YooKassaApiError, HTTPException):
                    pass

    period = PRO_PERIOD_PRICING.get(int(row["months"])) or {"label": f"{row['months']} мес"}
    if current_status == "succeeded":
        msg = f"Оплата прошла! Подписка Pro ({period['label']}) активирована для «{row['display_username']}»."
    elif current_status == "canceled":
        msg = "Оплата была отменена. Вы можете попробовать оплатить ещё раз."
    else:
        msg = "Ожидаем подтверждение платежа от ЮKassa..."

    return {
        "ok": True,
        "order_uuid": row["order_uuid"],
        "status": current_status,
        "paid": current_status == "succeeded",
        "username": row["display_username"],
        "months": int(row["months"]),
        "amount_rub": int(row["amount_rub"]),
        "receipt_email": row["receipt_email"],
        "message": msg,
    }


@app.post("/api/payments/yookassa/webhook")
async def yookassa_webhook(request: Request) -> dict:
    init_db()
    try:
        body = await request.json()
    except Exception as exc:
        raise HTTPException(
            status_code=status.HTTP_400_BAD_REQUEST, detail="Invalid JSON"
        ) from exc

    obj = body.get("object") or {}
    payment_id = str(obj.get("id") or "").strip()
    order_uuid = str((obj.get("metadata") or {}).get("order_uuid") or "").strip()
    if not payment_id:
        return {"ok": True}

    shop_id, secret_key = _yookassa_credentials()
    if not shop_id or not secret_key:
        raise HTTPException(
            status_code=status.HTTP_503_SERVICE_UNAVAILABLE,
            detail="YooKassa credentials not configured",
        )

    # Always verify payment state directly against YooKassa API instead of trusting incoming webhook JSON
    try:
        verified = _yookassa_request("GET", f"/payments/{payment_id}")
    except _YooKassaApiError as err:
        if err.status_code == 404:
            return {"ok": True}
        raise HTTPException(
            status_code=status.HTTP_502_BAD_GATEWAY, detail=err.message
        ) from err

    v_status = str(verified.get("status") or "").lower()
    v_order_uuid = str((verified.get("metadata") or {}).get("order_uuid") or order_uuid).strip()

    with contextlib.closing(get_conn()) as conn:
        row = conn.execute(
            "SELECT * FROM payment_orders WHERE yookassa_payment_id = ? OR order_uuid = ? LIMIT 1",
            (payment_id, v_order_uuid),
        ).fetchone()
        if row is None:
            return {"ok": True}
        with conn:
            if v_status == "succeeded" and verified.get("paid"):
                _finalize_paid_order(conn, row, verified)
            elif v_status == "canceled" and row["status"] == "pending":
                conn.execute(
                    "UPDATE payment_orders SET status = 'canceled' WHERE order_uuid = ? AND status = 'pending'",
                    (row["order_uuid"],),
                )

    return {"ok": True}


def _extract_admin_token(request: Request) -> str:
    cookie_tok = request.cookies.get(ADMIN_COOKIE_NAME, "").strip()
    if cookie_tok:
        return cookie_tok
    auth_hdr = request.headers.get("Authorization", "").strip()
    if auth_hdr.lower().startswith("bearer "):
        return auth_hdr[7:].strip()
    return request.headers.get("X-Admin-Token", "").strip()


def _require_admin(request: Request, conn: sqlite3.Connection) -> sqlite3.Row:
    token = _extract_admin_token(request)
    if not token:
        raise HTTPException(
            status_code=status.HTTP_401_UNAUTHORIZED,
            detail="Требуется авторизация администратора.",
        )
    now_ts = int(time.time())
    conn.execute("DELETE FROM admin_sessions WHERE expires_at <= ?", (now_ts,))
    row = conn.execute(
        """
        SELECT u.id, u.username, u.username_norm, COALESCE(u.email, '') AS email
        FROM admin_sessions s
        JOIN users u ON u.username_norm = s.username_norm
        WHERE s.token = ? AND s.expires_at > ? AND COALESCE(u.is_admin, 0) = 1
        """,
        (token, now_ts),
    ).fetchone()
    if row is None:
        raise HTTPException(
            status_code=status.HTTP_401_UNAUTHORIZED,
            detail="Сессия администратора истекла.",
        )
    return row


class AdminCreateUserRequest(BaseModel):
    username: str = Field(..., min_length=1, max_length=64)
    email: str = Field(..., min_length=1, max_length=128)
    password: str = Field(..., min_length=1, max_length=128)
    pro_months: int = Field(default=0, ge=0, le=12)
    is_admin: bool = False


class AdminGrantRequest(BaseModel):
    months: int = Field(..., ge=1, le=12)
    note: str = Field(default="", max_length=120)


class AdminRoleRequest(BaseModel):
    is_admin: bool


class AdminPasswordRequest(BaseModel):
    password: str = Field(..., min_length=6, max_length=64)


class AdminPromoRequest(BaseModel):
    code: str = Field(..., min_length=1, max_length=32)
    discount_pct: int = Field(..., ge=1, le=90)


@app.post("/api/admin/login")
async def admin_login(payload: LoginCredentials, response: Response) -> dict:
    init_db()
    ident_norm = payload.username.strip().lower()
    if not ident_norm or not payload.password:
        raise HTTPException(
            status_code=status.HTTP_400_BAD_REQUEST,
            detail="Введите логин и пароль администратора.",
        )
    now_ts = int(time.time())
    with contextlib.closing(get_conn()) as conn:
        row = conn.execute(
            """
            SELECT username, username_norm, COALESCE(email, '') AS email, password_hash, COALESCE(is_admin, 0) AS is_admin
            FROM users
            WHERE username_norm = ? OR email_norm = ?
            """,
            (ident_norm, ident_norm),
        ).fetchone()
        if row is None or not bcrypt.checkpw(
            payload.password.encode("utf-8"), row["password_hash"].encode("utf-8")
        ):
            raise HTTPException(
                status_code=status.HTTP_401_UNAUTHORIZED,
                detail="Неверный логин или пароль.",
            )
        if not int(row["is_admin"]):
            raise HTTPException(
                status_code=status.HTTP_403_FORBIDDEN,
                detail="У этого аккаунта нет прав администратора.",
            )
        token = secrets.token_urlsafe(32)
        with conn:
            conn.execute("DELETE FROM admin_sessions WHERE expires_at <= ?", (now_ts,))
            conn.execute(
                "INSERT INTO admin_sessions (token, username_norm, created_at, expires_at) VALUES (?, ?, ?, ?)",
                (token, row["username_norm"], now_ts, now_ts + ADMIN_SESSION_TTL),
            )
    response.set_cookie(
        key=ADMIN_COOKIE_NAME,
        value=token,
        max_age=ADMIN_SESSION_TTL,
        httponly=True,
        samesite="lax",
    )
    return {
        "ok": True,
        "username": row["username"],
        "email": row["email"],
    }


@app.post("/api/admin/logout")
async def admin_logout(request: Request, response: Response) -> dict:
    init_db()
    token = _extract_admin_token(request)
    if token:
        with contextlib.closing(get_conn()) as conn:
            with conn:
                conn.execute("DELETE FROM admin_sessions WHERE token = ?", (token,))
    response.delete_cookie(ADMIN_COOKIE_NAME)
    return {"ok": True}


@app.get("/api/admin/me")
async def admin_me(request: Request) -> dict:
    init_db()
    with contextlib.closing(get_conn()) as conn:
        admin_user = _require_admin(request, conn)
    return {
        "ok": True,
        "username": admin_user["username"],
        "email": admin_user["email"],
    }


@app.get("/api/admin/overview")
async def admin_overview(request: Request, q: str = "") -> dict:
    init_db()
    search = q.strip().lower()
    now_ts = int(time.time())
    with contextlib.closing(get_conn()) as conn:
        _require_admin(request, conn)
        all_users = conn.execute(
            """
            SELECT id, username, username_norm, COALESCE(email, '') AS email, COALESCE(is_admin, 0) AS is_admin, created_at
            FROM users
            ORDER BY id DESC
            """
        ).fetchall()

        users_out = []
        pro_count = 0
        for u in all_users:
            sub = _get_user_subscription(conn, u["username_norm"])
            if sub.active:
                pro_count += 1
            if search and search not in u["username_norm"] and search not in u["email"].lower():
                continue
            users_out.append(
                {
                    "id": u["id"],
                    "username": u["username"],
                    "email": u["email"],
                    "is_admin": bool(u["is_admin"]),
                    "created_at": u["created_at"],
                    "subscription": sub.model_dump(),
                }
            )

        sub_rows = conn.execute(
            """
            SELECT s.id, COALESCE(u.username, s.username_norm) AS username, s.username_norm,
                   s.months, s.amount_rub, s.method, COALESCE(s.receipt_email, '') AS receipt_email,
                   COALESCE(s.promo_code, '') AS promo_code, COALESCE(s.revoked, 0) AS revoked,
                   COALESCE(s.note, '') AS note, s.created_at
            FROM subscriptions s
            LEFT JOIN users u ON u.username_norm = s.username_norm
            ORDER BY s.id DESC
            LIMIT 120
            """
        ).fetchall()

        subs_out = []
        active_subs = 0
        revenue_rub = 0
        for s in sub_rows:
            revoked = bool(s["revoked"])
            expires_at = int(s["created_at"]) + int(s["months"]) * 30 * 86400
            if not revoked:
                revenue_rub += int(s["amount_rub"] or 0)
            if revoked:
                sub_state = "revoked"
            elif expires_at > now_ts:
                sub_state = "active"
                active_subs += 1
            else:
                sub_state = "expired"
            subs_out.append(
                {
                    "id": s["id"],
                    "username": s["username"],
                    "months": s["months"],
                    "amount_rub": s["amount_rub"],
                    "method": s["method"],
                    "receipt_email": s["receipt_email"],
                    "promo_code": s["promo_code"],
                    "note": s["note"],
                    "status": sub_state,
                    "created_at": s["created_at"],
                    "expires_at": expires_at,
                }
            )

        totals = conn.execute(
            "SELECT COUNT(*) AS cnt, COALESCE(SUM(CASE WHEN COALESCE(revoked, 0)=0 THEN amount_rub ELSE 0 END), 0) AS rev FROM subscriptions"
        ).fetchone()

        promo_rows = conn.execute(
            "SELECT code, discount_pct, active, created_at FROM promo_codes ORDER BY created_at DESC, code ASC"
        ).fetchall()
        promos_out = [
            {
                "code": p["code"],
                "discount_pct": int(p["discount_pct"]),
                "active": bool(p["active"]),
                "created_at": p["created_at"],
            }
            for p in promo_rows
        ]

    return {
        "ok": True,
        "db_file": DB_PATH.name,
        "stats": {
            "total_users": len(all_users),
            "pro_users": pro_count,
            "total_subscriptions": int(totals["cnt"] or 0),
            "active_subscriptions": active_subs,
            "total_revenue_rub": int(totals["rev"] or 0),
            "active_promos": sum(1 for p in promos_out if p["active"]),
        },
        "users": users_out,
        "subscriptions": subs_out,
        "promos": promos_out,
    }


@app.post("/api/admin/users")
async def admin_create_user(request: Request, payload: AdminCreateUserRequest) -> dict:
    init_db()
    username, email = _validate_registration(payload.username, payload.email, payload.password)
    username_norm = username.lower()
    email_norm = email.lower()
    pw_hash = bcrypt.hashpw(payload.password.encode("utf-8"), bcrypt.gensalt()).decode("utf-8")
    now_ts = int(time.time())

    with contextlib.closing(get_conn()) as conn:
        _require_admin(request, conn)
        with conn:
            if conn.execute(
                "SELECT 1 FROM users WHERE username_norm = ?", (username_norm,)
            ).fetchone():
                raise HTTPException(
                    status_code=status.HTTP_409_CONFLICT,
                    detail="Пользователь с таким логином уже существует.",
                )
            if conn.execute(
                "SELECT 1 FROM users WHERE email_norm = ?", (email_norm,)
            ).fetchone():
                raise HTTPException(
                    status_code=status.HTTP_409_CONFLICT,
                    detail="Эта почта уже зарегистрирована.",
                )
            conn.execute(
                """
                INSERT INTO users (username, username_norm, email, email_norm, password_hash, is_admin, created_at)
                VALUES (?, ?, ?, ?, ?, ?, ?)
                """,
                (username, username_norm, email, email_norm, pw_hash, 1 if payload.is_admin else 0, now_ts),
            )
            if payload.pro_months > 0:
                conn.execute(
                    """
                    INSERT INTO subscriptions (username_norm, months, amount_rub, method, receipt_email, promo_code, revoked, note, created_at)
                    VALUES (?, ?, 0, 'admin', ?, '', 0, 'Выдано при создании', ?)
                    """,
                    (username_norm, payload.pro_months, email, now_ts),
                )
        sub = _get_user_subscription(conn, username_norm)
    return {"ok": True, "username": username, "subscription": sub.model_dump()}


@app.post("/api/admin/users/{username}/grant")
async def admin_grant_subscription(
    username: str, request: Request, payload: AdminGrantRequest
) -> dict:
    init_db()
    target_norm = username.strip().lower()
    now_ts = int(time.time())
    with contextlib.closing(get_conn()) as conn:
        admin_user = _require_admin(request, conn)
        row = conn.execute(
            "SELECT username, username_norm, COALESCE(email, '') AS email FROM users WHERE username_norm = ?",
            (target_norm,),
        ).fetchone()
        if row is None:
            raise HTTPException(status_code=status.HTTP_404_NOT_FOUND, detail="Пользователь не найден.")
        note = payload.note.strip() or f"Выдано админом ({admin_user['username']})"
        with conn:
            conn.execute(
                """
                INSERT INTO subscriptions (username_norm, months, amount_rub, method, receipt_email, promo_code, revoked, note, created_at)
                VALUES (?, ?, 0, 'admin', ?, '', 0, ?, ?)
                """,
                (target_norm, payload.months, row["email"], note, now_ts),
            )
        sub = _get_user_subscription(conn, target_norm)
    return {"ok": True, "username": row["username"], "subscription": sub.model_dump()}


@app.post("/api/admin/users/{username}/revoke")
async def admin_revoke_subscription(username: str, request: Request) -> dict:
    init_db()
    target_norm = username.strip().lower()
    with contextlib.closing(get_conn()) as conn:
        _require_admin(request, conn)
        row = conn.execute(
            "SELECT username, username_norm FROM users WHERE username_norm = ?",
            (target_norm,),
        ).fetchone()
        if row is None:
            raise HTTPException(status_code=status.HTTP_404_NOT_FOUND, detail="Пользователь не найден.")
        with conn:
            conn.execute(
                "UPDATE subscriptions SET revoked = 1 WHERE username_norm = ? AND COALESCE(revoked, 0) = 0",
                (target_norm,),
            )
        sub = _get_user_subscription(conn, target_norm)
    return {"ok": True, "username": row["username"], "subscription": sub.model_dump()}


@app.post("/api/admin/users/{username}/role")
async def admin_set_role(
    username: str, request: Request, payload: AdminRoleRequest
) -> dict:
    init_db()
    target_norm = username.strip().lower()
    with contextlib.closing(get_conn()) as conn:
        admin_user = _require_admin(request, conn)
        if target_norm == admin_user["username_norm"] and not payload.is_admin:
            raise HTTPException(
                status_code=status.HTTP_400_BAD_REQUEST,
                detail="Нельзя снять права администратора со своей учётной записи.",
            )
        with conn:
            res = conn.execute(
                "UPDATE users SET is_admin = ? WHERE username_norm = ?",
                (1 if payload.is_admin else 0, target_norm),
            )
            if res.rowcount == 0:
                raise HTTPException(status_code=status.HTTP_404_NOT_FOUND, detail="Пользователь не найден.")
            if not payload.is_admin:
                conn.execute("DELETE FROM admin_sessions WHERE username_norm = ?", (target_norm,))
    return {"ok": True}


@app.post("/api/admin/users/{username}/password")
async def admin_reset_password(
    username: str, request: Request, payload: AdminPasswordRequest
) -> dict:
    init_db()
    target_norm = username.strip().lower()
    pw_hash = bcrypt.hashpw(payload.password.encode("utf-8"), bcrypt.gensalt()).decode("utf-8")
    with contextlib.closing(get_conn()) as conn:
        _require_admin(request, conn)
        with conn:
            res = conn.execute(
                "UPDATE users SET password_hash = ? WHERE username_norm = ?",
                (pw_hash, target_norm),
            )
            if res.rowcount == 0:
                raise HTTPException(status_code=status.HTTP_404_NOT_FOUND, detail="Пользователь не найден.")
    return {"ok": True}


@app.delete("/api/admin/users/{username}")
async def admin_delete_user(username: str, request: Request) -> dict:
    init_db()
    target_norm = username.strip().lower()
    with contextlib.closing(get_conn()) as conn:
        admin_user = _require_admin(request, conn)
        if target_norm == admin_user["username_norm"]:
            raise HTTPException(
                status_code=status.HTTP_400_BAD_REQUEST,
                detail="Нельзя удалить текущую учётную запись администратора.",
            )
        with conn:
            res = conn.execute("DELETE FROM users WHERE username_norm = ?", (target_norm,))
            if res.rowcount == 0:
                raise HTTPException(status_code=status.HTTP_404_NOT_FOUND, detail="Пользователь не найден.")
            conn.execute("DELETE FROM subscriptions WHERE username_norm = ?", (target_norm,))
            conn.execute("DELETE FROM admin_sessions WHERE username_norm = ?", (target_norm,))
    return {"ok": True}


@app.post("/api/admin/promos")
async def admin_upsert_promo(request: Request, payload: AdminPromoRequest) -> dict:
    init_db()
    code = payload.code.strip().upper()
    if not PROMO_RE.fullmatch(code):
        raise HTTPException(
            status_code=status.HTTP_400_BAD_REQUEST,
            detail="Код промокода: 3–24 латинских символа, цифры, _ или -.",
        )
    now_ts = int(time.time())
    with contextlib.closing(get_conn()) as conn:
        _require_admin(request, conn)
        with conn:
            conn.execute(
                """
                INSERT INTO promo_codes (code, discount_pct, active, created_at)
                VALUES (?, ?, 1, ?)
                ON CONFLICT(code) DO UPDATE SET discount_pct = excluded.discount_pct, active = 1
                """,
                (code, payload.discount_pct, now_ts),
            )
    return {"ok": True, "code": code, "discount_pct": payload.discount_pct}


@app.post("/api/admin/promos/{code}/toggle")
async def admin_toggle_promo(code: str, request: Request) -> dict:
    init_db()
    norm_code = code.strip().upper()
    with contextlib.closing(get_conn()) as conn:
        _require_admin(request, conn)
        row = conn.execute(
            "SELECT active FROM promo_codes WHERE code = ?", (norm_code,)
        ).fetchone()
        if row is None:
            raise HTTPException(status_code=status.HTTP_404_NOT_FOUND, detail="Промокод не найден.")
        next_active = 0 if int(row["active"]) else 1
        with conn:
            conn.execute(
                "UPDATE promo_codes SET active = ? WHERE code = ?",
                (next_active, norm_code),
            )
    return {"ok": True, "active": bool(next_active)}


@app.delete("/api/admin/promos/{code}")
async def admin_delete_promo(code: str, request: Request) -> dict:
    init_db()
    norm_code = code.strip().upper()
    with contextlib.closing(get_conn()) as conn:
        _require_admin(request, conn)
        with conn:
            res = conn.execute("DELETE FROM promo_codes WHERE code = ?", (norm_code,))
            if res.rowcount == 0:
                raise HTTPException(status_code=status.HTTP_404_NOT_FOUND, detail="Промокод не найден.")
    return {"ok": True}


if __name__ == "__main__":
    import uvicorn

    host = os.environ.get("HOST", "0.0.0.0")
    port = int(os.environ.get("PORT", "8000"))
    uvicorn.run(app, host=host, port=port)
