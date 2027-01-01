from __future__ import annotations

import base64
import contextlib
import hashlib
import hmac
import json
import os
import re
import secrets
import sqlite3
import threading
import time
import urllib.error
import urllib.parse
import urllib.request
import uuid
from collections import defaultdict, deque
from contextlib import asynccontextmanager
from decimal import Decimal, InvalidOperation
from pathlib import Path

import bcrypt
from fastapi import FastAPI, HTTPException, Request, Response, status
from fastapi.middleware.cors import CORSMiddleware
from fastapi.responses import (
    FileResponse,
    JSONResponse,
    PlainTextResponse,
    RedirectResponse,
    StreamingResponse,
)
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
EMAIL_RE = re.compile(r"^[A-Za-z0-9.!#$%&'*+/=?^_`{|}~-]+@[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)+$")
PROMO_RE = re.compile(r"^[A-Z0-9_-]{3,24}$")
REF_RE = re.compile(r"^[A-Za-z0-9_.-]{3,24}-[0-9a-f]{20}$")
ORDER_UUID_RE = re.compile(r"^[0-9a-f]{32}$")
YOOKASSA_ID_RE = re.compile(r"^[A-Za-z0-9_-]{8,64}$")
CONTROL_CHARS_RE = re.compile(r"[\x00-\x08\x0b\x0c\x0e-\x1f\x7f]")

ALLOWED_SUPPORT_CATEGORIES = {
    "Оверлей в игре",
    "Миникарта и вижен",
    "Подбор и драфт",
    "Сборки и предметы",
    "Озвучка и таймеры",
    "Вход и подписка",
    "Другое",
}

ADMIN_COOKIE_NAME = "db_admin_session"
ADMIN_SESSION_TTL = 86400
CLIENT_SESSION_TTL = 90 * 86400
MAX_JSON_BODY_BYTES = 32 * 1024
MAX_SUPPORT_BODY_BYTES = 2_500_000
MAX_SCREENSHOT_RAW_BYTES = 380 * 1024

REF_ALPHABET = "ABCDEFGHJKLMNPQRSTUVWXYZ23456789"
_DUMMY_BCRYPT_HASH = bcrypt.hashpw(b"dotabooster-timing-guard", bcrypt.gensalt())

_RELEASE_CACHE: dict = {"ts": 0.0, "data": None}
_PENDING_ORDER_SYNC_TS: dict[str, float] = {}
_RATE_LOCK = threading.Lock()
_RATE_BUCKETS: dict[str, deque[float]] = defaultdict(deque)
_INIT_LOCK = threading.Lock()
_INITIALIZED_DB_PATHS: set[str] = set()

DEFAULT_PROMO_DISCOUNTS = {
    "DOTA10": 10,
    "BOOST15": 15,
    "PRO20": 20,
}

CSP_POLICY = (
    "default-src 'self'; "
    "script-src 'self' https://mc.yandex.ru https://yastatic.net; "
    "style-src 'self' 'unsafe-inline'; "
    "img-src 'self' data: blob: https://mc.yandex.ru; "
    "font-src 'self'; "
    "connect-src 'self' https://mc.yandex.ru https://mc.yandex.com wss://mc.yandex.ru; "
    "frame-src 'self' https://mc.yandex.ru; "
    "object-src 'none'; "
    "base-uri 'self'; "
    "frame-ancestors 'none'; "
    "form-action 'self'"
)


def get_conn() -> sqlite3.Connection:
    DB_PATH.parent.mkdir(parents=True, exist_ok=True)
    conn = sqlite3.connect(
        DB_PATH,
        timeout=10.0,
        isolation_level=None,
        check_same_thread=False,
    )
    conn.row_factory = sqlite3.Row
    conn.execute("PRAGMA foreign_keys = ON;")
    conn.execute("PRAGMA busy_timeout = 5000;")
    return conn


@contextlib.contextmanager
def tx_immediate(conn: sqlite3.Connection):
    """Explicit IMMEDIATE SQLite transaction preventing concurrent write races."""
    conn.execute("BEGIN IMMEDIATE")
    try:
        yield
    except BaseException:
        if conn.in_transaction:
            conn.execute("ROLLBACK")
        raise
    else:
        if conn.in_transaction:
            conn.execute("COMMIT")


def _hash_token(token: str) -> str:
    return hashlib.sha256(token.encode("utf-8")).hexdigest()


def _clean_text(val: str, *, multiline: bool = False) -> str:
    s = (val or "").strip()
    if multiline:
        s = re.sub(r"[\x00-\x08\x0b\x0c\x0e-\x1f\x7f]", "", s)
    else:
        s = re.sub(r"[\x00-\x1f\x7f]", "", s)
    return s


def _validate_password_policy(password: str) -> None:
    if len(password) < 6 or len(password) > 64:
        raise HTTPException(
            status_code=status.HTTP_400_BAD_REQUEST,
            detail="Пароль должен содержать от 6 до 64 символов.",
        )
    if CONTROL_CHARS_RE.search(password):
        raise HTTPException(
            status_code=status.HTTP_400_BAD_REQUEST,
            detail="Пароль содержит недопустимые управляющие символы.",
        )
    # bcrypt enforces a hard 72-byte limit on UTF-8 input
    if len(password.encode("utf-8")) > 72:
        raise HTTPException(
            status_code=status.HTTP_400_BAD_REQUEST,
            detail="Пароль слишком длинный (максимум 72 байта в UTF-8).",
        )


def _client_ip(request: Request) -> str:
    xff = (request.headers.get("x-forwarded-for") or "").strip()
    if xff:
        first = xff.split(",")[0].strip()
        if first:
            return first[:64]
    if request.client and request.client.host:
        return str(request.client.host)[:64]
    return "unknown"


def _check_rate_limit(bucket: str, request: Request, limit: int, window_sec: int) -> None:
    now = time.monotonic()
    key = f"{bucket}:{_client_ip(request)}"
    with _RATE_LOCK:
        dq = _RATE_BUCKETS[key]
        cutoff = now - window_sec
        while dq and dq[0] <= cutoff:
            dq.popleft()
        if len(dq) >= limit:
            raise HTTPException(
                status_code=status.HTTP_429_TOO_MANY_REQUESTS,
                detail="Слишком много попыток. Попробуйте через несколько минут.",
            )
        dq.append(now)


def _is_https_request(request: Request) -> bool:
    proto = (request.headers.get("x-forwarded-proto") or request.url.scheme or "http").split(",")[0]
    return proto.strip().lower() == "https"


def _get_referral_secret(conn: sqlite3.Connection) -> bytes:
    env_sec = (os.environ.get("REFERRAL_SECRET") or "").strip()
    if env_sec:
        return env_sec.encode("utf-8")
    row = conn.execute(
        "SELECT value FROM app_meta WHERE key = 'referral_hmac_secret'"
    ).fetchone()
    if row and row["value"]:
        return str(row["value"]).encode("utf-8")
    generated = secrets.token_hex(32)
    conn.execute(
        "INSERT OR REPLACE INTO app_meta (key, value) VALUES ('referral_hmac_secret', ?)",
        (generated,),
    )
    return generated.encode("utf-8")


def _sign_referral_token(
    secret: bytes, username: str, nonce_hex: str | None = None
) -> str:
    clean_user = _clean_text(username)
    nonce = (nonce_hex or "").strip().lower()
    if not re.fullmatch(r"[0-9a-f]{8}", nonce):
        nonce = secrets.token_hex(4)
    msg = f"{clean_user.lower()}:{nonce}".encode("utf-8")
    sig = hmac.new(secret, msg, hashlib.sha256).hexdigest()[:12]
    return f"{clean_user}-{nonce}{sig}"


def _generate_referral_code(
    conn: sqlite3.Connection, username: str, nonce_hex: str | None = None
) -> str:
    secret = _get_referral_secret(conn)
    return _sign_referral_token(secret, username, nonce_hex)


def _extract_ref_code(raw: str) -> str:
    clean = _clean_text(raw)
    if not clean:
        return ""
    if "ref=" in clean:
        try:
            parsed = urllib.parse.urlparse(
                clean if "://" in clean else f"https://dotabooster.online/?{clean.lstrip('?')}"
            )
            qs = urllib.parse.parse_qs(parsed.query)
            candidate = (qs.get("ref") or [""])[0].strip()
            if candidate:
                clean = candidate
        except Exception:
            pass
    if "-" in clean:
        u_raw, h_raw = clean.rsplit("-", 1)
        clean = f"{u_raw}-{h_raw.lower()}"
    if len(clean) > 64 or not REF_RE.fullmatch(clean):
        return ""
    return clean


def _resolve_referrer_row(conn: sqlite3.Connection, raw_ref: str) -> sqlite3.Row | None:
    token = _extract_ref_code(raw_ref)
    if not token or "-" not in token:
        return None
    u_part, hash_part = token.rsplit("-", 1)
    if len(hash_part) != 20:
        return None
    nonce, sig = hash_part[:8].lower(), hash_part[8:].lower()
    u_norm = u_part.lower()
    row = conn.execute(
        """
        SELECT username, username_norm, COALESCE(email_norm, '') AS email_norm,
               COALESCE(referral_code, '') AS referral_code
        FROM users
        WHERE username_norm = ?
        LIMIT 1
        """,
        (u_norm,),
    ).fetchone()
    if row is None:
        return None
    secret = _get_referral_secret(conn)
    expected_sig = hmac.new(
        secret, f"{u_norm}:{nonce}".encode("utf-8"), hashlib.sha256
    ).hexdigest()[:12]
    if not hmac.compare_digest(sig, expected_sig):
        return None
    canonical = f"{row['username']}-{nonce}{sig}"
    stored_rc = str(row["referral_code"] or "").strip()
    if stored_rc and not hmac.compare_digest(stored_rc.lower(), canonical.lower()):
        return None
    return row


def _resolve_referrer(
    conn: sqlite3.Connection, raw_ref: str, exclude_username_norm: str = ""
) -> tuple[str, str, str] | None:
    row = _resolve_referrer_row(conn, raw_ref)
    if row is None:
        return None
    if exclude_username_norm and row["username_norm"] == _clean_text(exclude_username_norm).lower():
        return None
    rc = str(row["referral_code"] or "").strip() or _extract_ref_code(raw_ref)
    return row["username"], row["username_norm"], rc


def _is_self_referral_attempt(
    conn: sqlite3.Connection,
    raw_ref: str,
    *,
    target_username_or_email: str = "",
    target_email: str = "",
    target_ref_code: str = "",
) -> tuple[bool, sqlite3.Row | None]:
    ref_row = _resolve_referrer_row(conn, raw_ref)
    if ref_row is None:
        return False, None

    ref_unorm = str(ref_row["username_norm"] or "").lower()
    ref_email = str(ref_row["email_norm"] or "").lower()
    ref_rc = str(ref_row["referral_code"] or "").lower()

    ident_norm = _clean_text(target_username_or_email).lower()
    email_norm = _clean_text(target_email).lower()
    rc_norm = _clean_text(target_ref_code).lower()

    if ident_norm and ident_norm == ref_unorm:
        return True, ref_row
    if ref_email and ((ident_norm and ident_norm == ref_email) or (email_norm and email_norm == ref_email)):
        return True, ref_row
    if rc_norm and ref_rc and rc_norm == ref_rc:
        return True, ref_row

    if ident_norm:
        u_row = conn.execute(
            """
            SELECT username_norm, COALESCE(email_norm, '') AS email_norm,
                   COALESCE(referral_code, '') AS referral_code
            FROM users
            WHERE username_norm = ? OR email_norm = ?
            LIMIT 1
            """,
            (ident_norm, ident_norm),
        ).fetchone()
        if u_row is not None:
            if u_row["username_norm"] == ref_unorm:
                return True, ref_row
            if ref_email and u_row["email_norm"] and u_row["email_norm"] == ref_email:
                return True, ref_row
            if ref_rc and u_row["referral_code"] and str(u_row["referral_code"]).lower() == ref_rc:
                return True, ref_row

    if email_norm:
        e_row = conn.execute(
            """
            SELECT username_norm, COALESCE(email_norm, '') AS email_norm,
                   COALESCE(referral_code, '') AS referral_code
            FROM users
            WHERE email_norm = ?
            LIMIT 1
            """,
            (email_norm,),
        ).fetchone()
        if e_row is not None:
            if e_row["username_norm"] == ref_unorm:
                return True, ref_row
            if ref_email and e_row["email_norm"] == ref_email:
                return True, ref_row
            if ref_rc and e_row["referral_code"] and str(e_row["referral_code"]).lower() == ref_rc:
                return True, ref_row

    return False, ref_row


def _attach_referral_if_eligible(
    conn: sqlite3.Connection,
    referred_norm: str,
    raw_ref: str,
    *,
    allow_existing_user: bool = False,
    receipt_email_norm: str = "",
) -> bool:
    is_self, ref_row = _is_self_referral_attempt(
        conn,
        raw_ref,
        target_username_or_email=referred_norm,
        target_email=receipt_email_norm,
    )
    if is_self or ref_row is None:
        return False
    referrer_norm = str(ref_row["username_norm"])
    ref_code = str(ref_row["referral_code"] or "").strip() or _extract_ref_code(raw_ref)
    if not referrer_norm or referrer_norm == referred_norm or not ref_code:
        return False
    user_row = conn.execute(
        """
        SELECT COALESCE(referred_by, '') AS referred_by,
               COALESCE(email_norm, '') AS email_norm,
               COALESCE(referral_code, '') AS referral_code
        FROM users
        WHERE username_norm = ?
        """,
        (referred_norm,),
    ).fetchone()
    if user_row is None or user_row["referred_by"]:
        return False
    if ref_row["email_norm"] and user_row["email_norm"] and user_row["email_norm"] == ref_row["email_norm"]:
        return False
    if ref_row["email_norm"] and receipt_email_norm and receipt_email_norm == ref_row["email_norm"]:
        return False
    if user_row["referral_code"] and str(user_row["referral_code"]).lower() == ref_code.lower():
        return False
    if conn.execute(
        "SELECT 1 FROM referrals WHERE referred_norm = ?", (referred_norm,)
    ).fetchone() is not None:
        return False
    if allow_existing_user:
        # Prevent gaming old paid accounts retroactively via referral links
        has_prior_sub = conn.execute(
            "SELECT 1 FROM subscriptions WHERE username_norm = ? LIMIT 1",
            (referred_norm,),
        ).fetchone()
        has_paid_order = conn.execute(
            "SELECT 1 FROM payment_orders WHERE username_norm = ? AND status = 'succeeded' LIMIT 1",
            (referred_norm,),
        ).fetchone()
        if has_prior_sub is not None or has_paid_order is not None:
            return False

    now_ts = int(time.time())
    conn.execute(
        """
        INSERT OR IGNORE INTO referrals (referrer_norm, referred_norm, referral_code, reward_months, reward_days, rewarded, created_at)
        VALUES (?, ?, ?, 0, 10, 0, ?)
        """,
        (referrer_norm, referred_norm, ref_code, now_ts),
    )
    conn.execute(
        "UPDATE users SET referred_by = ? WHERE username_norm = ? AND COALESCE(referred_by, '') = ''",
        (referrer_norm, referred_norm),
    )
    return True


def _user_referral_stats(conn: sqlite3.Connection, username_norm: str) -> tuple[str, int, int]:
    u_row = conn.execute(
        "SELECT COALESCE(referral_code, '') AS referral_code FROM users WHERE username_norm = ?",
        (username_norm,),
    ).fetchone()
    code = (u_row["referral_code"] if u_row else "") or ""
    agg = conn.execute(
        """
        SELECT COUNT(*) AS invited,
               COALESCE(SUM(CASE WHEN rewarded = 1 THEN COALESCE(NULLIF(reward_days, 0), reward_months * 10, 10) ELSE 0 END), 0) AS rewarded_days
        FROM referrals
        WHERE referrer_norm = ?
        """,
        (username_norm,),
    ).fetchone()
    invited = int(agg["invited"] or 0) if agg else 0
    rewarded_days = int(agg["rewarded_days"] or 0) if agg else 0
    return code, invited, rewarded_days


def _build_referral_link(code: str, base_url: str = "") -> str:
    clean = code.strip()
    if not clean:
        return ""
    base = (base_url or SITE_URL).rstrip("/")
    return f"{base}/?tab=pricing&ref={urllib.parse.quote(clean, safe='')}"


def init_db(force: bool = False) -> None:
    db_key = str(DB_PATH.resolve())
    if not force and db_key in _INITIALIZED_DB_PATHS and DB_PATH.exists():
        return
    with _INIT_LOCK:
        if not force and db_key in _INITIALIZED_DB_PATHS and DB_PATH.exists():
            return
        now_ts = int(time.time())
        with contextlib.closing(get_conn()) as conn:
            try:
                conn.execute("PRAGMA journal_mode = WAL;")
            except sqlite3.OperationalError:
                pass
            with tx_immediate(conn):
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
                        referral_code TEXT,
                        referred_by TEXT DEFAULT '',
                        referral_rewarded INTEGER NOT NULL DEFAULT 0,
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
                if "referral_code" not in cols:
                    conn.execute("ALTER TABLE users ADD COLUMN referral_code TEXT")
                if "referred_by" not in cols:
                    conn.execute("ALTER TABLE users ADD COLUMN referred_by TEXT DEFAULT ''")
                if "referral_rewarded" not in cols:
                    conn.execute("ALTER TABLE users ADD COLUMN referral_rewarded INTEGER NOT NULL DEFAULT 0")
                conn.execute(
                    """
                    CREATE UNIQUE INDEX IF NOT EXISTS idx_users_email_norm
                    ON users (email_norm)
                    WHERE email_norm IS NOT NULL
                    """
                )
                conn.execute(
                    """
                    CREATE UNIQUE INDEX IF NOT EXISTS idx_users_referral_code
                    ON users (referral_code)
                    WHERE referral_code IS NOT NULL AND referral_code != ''
                    """
                )
                conn.execute(
                    """
                    CREATE TABLE IF NOT EXISTS referrals (
                        id INTEGER PRIMARY KEY AUTOINCREMENT,
                        referrer_norm TEXT NOT NULL,
                        referred_norm TEXT NOT NULL UNIQUE,
                        referral_code TEXT NOT NULL,
                        reward_months INTEGER NOT NULL DEFAULT 0,
                        reward_days INTEGER NOT NULL DEFAULT 10,
                        rewarded INTEGER NOT NULL DEFAULT 0,
                        rewarded_at INTEGER DEFAULT 0,
                        created_at INTEGER NOT NULL
                    )
                    """
                )
                ref_cols = {
                    row["name"]
                    for row in conn.execute("PRAGMA table_info(referrals)").fetchall()
                }
                if "reward_days" not in ref_cols:
                    conn.execute("ALTER TABLE referrals ADD COLUMN reward_days INTEGER NOT NULL DEFAULT 10")
                    conn.execute("UPDATE referrals SET reward_days = 10 WHERE COALESCE(rewarded, 0) = 0")
                conn.execute(
                    "CREATE INDEX IF NOT EXISTS idx_referrals_referrer ON referrals (referrer_norm)"
                )
                conn.execute(
                    """
                    CREATE TABLE IF NOT EXISTS subscriptions (
                        id INTEGER PRIMARY KEY AUTOINCREMENT,
                        username_norm TEXT NOT NULL,
                        months INTEGER NOT NULL DEFAULT 0,
                        days INTEGER NOT NULL DEFAULT 0,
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
                if "days" not in sub_cols:
                    conn.execute("ALTER TABLE subscriptions ADD COLUMN days INTEGER NOT NULL DEFAULT 0")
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
                conn.execute(
                    "CREATE INDEX IF NOT EXISTS idx_orders_user_status ON payment_orders (username_norm, status)"
                )
                conn.execute(
                    """
                    CREATE TABLE IF NOT EXISTS support_alerts (
                        id INTEGER PRIMARY KEY AUTOINCREMENT,
                        username TEXT NOT NULL DEFAULT '',
                        contact TEXT NOT NULL DEFAULT '',
                        category TEXT NOT NULL DEFAULT 'Другое',
                        title TEXT NOT NULL,
                        description TEXT NOT NULL,
                        screenshots_json TEXT NOT NULL DEFAULT '[]',
                        app_version TEXT NOT NULL DEFAULT '',
                        status TEXT NOT NULL DEFAULT 'new',
                        created_at INTEGER NOT NULL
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
                    admin_ref = _generate_referral_code(conn, "admin")
                    conn.execute(
                        """
                        INSERT INTO users (username, username_norm, email, email_norm, password_hash, is_admin, referral_code, created_at)
                        VALUES (?, ?, ?, ?, ?, 1, ?, ?)
                        """,
                        ("admin", "admin", "admin@dotabooster.local", "admin@dotabooster.local", pw_hash, admin_ref, now_ts),
                    )
                else:
                    conn.execute(
                        "UPDATE users SET is_admin = 1 WHERE username_norm = 'admin'"
                    )

                # Backfill or upgrade legacy referral codes to HMAC-signed <login>-<20hex> tokens
                all_ref_rows = conn.execute(
                    "SELECT id, username, COALESCE(referral_code, '') AS referral_code FROM users"
                ).fetchall()
                for mr in all_ref_rows:
                    existing_rc = str(mr["referral_code"] or "").strip()
                    if not existing_rc or not REF_RE.fullmatch(existing_rc) or _resolve_referrer(conn, existing_rc) is None:
                        conn.execute(
                            "UPDATE users SET referral_code = ? WHERE id = ?",
                            (_generate_referral_code(conn, mr["username"]), mr["id"]),
                        )
                # Scrub any self-referral anomalies defensively
                conn.execute("DELETE FROM referrals WHERE lower(referrer_norm) = lower(referred_norm)")
                conn.execute("UPDATE users SET referred_by = '' WHERE lower(COALESCE(referred_by, '')) = lower(username_norm)")
        _INITIALIZED_DB_PATHS.add(db_key)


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


def _allowed_origins() -> list[str]:
    origins = {
        SITE_URL,
        "https://dotabooster.online",
        "http://127.0.0.1:8000",
        "http://localhost:8000",
        "http://127.0.0.1:18080",
    }
    return [o for o in origins if o]


app.add_middleware(
    CORSMiddleware,
    allow_origins=_allowed_origins(),
    allow_credentials=False,
    allow_methods=["GET", "POST", "DELETE", "OPTIONS"],
    allow_headers=["Content-Type", "Authorization", "X-Admin-Token"],
)


@app.middleware("http")
async def security_and_size_middleware(request: Request, call_next):
    path = request.url.path or "/"
    if request.method in {"POST", "PUT", "PATCH"}:
        limit = MAX_SUPPORT_BODY_BYTES if path == "/api/support/alerts" else MAX_JSON_BODY_BYTES
        cl_raw = request.headers.get("content-length")
        if cl_raw:
            try:
                if int(cl_raw) > limit:
                    return JSONResponse(
                        status_code=status.HTTP_413_REQUEST_ENTITY_TOO_LARGE,
                        content={"detail": "Превышен допустимый размер запроса."},
                    )
            except ValueError:
                return JSONResponse(
                    status_code=status.HTTP_400_BAD_REQUEST,
                    content={"detail": "Некорректный заголовок Content-Length."},
                )
        body_bytes = await request.body()
        if len(body_bytes) > limit:
            return JSONResponse(
                status_code=status.HTTP_413_REQUEST_ENTITY_TOO_LARGE,
                content={"detail": "Превышен допустимый размер запроса."},
            )

    response = await call_next(request)
    response.headers.setdefault("X-Content-Type-Options", "nosniff")
    response.headers.setdefault("X-Frame-Options", "DENY")
    response.headers.setdefault("Referrer-Policy", "strict-origin-when-cross-origin")
    response.headers.setdefault("Permissions-Policy", "camera=(), microphone=(), geolocation=()")
    response.headers.setdefault("Cross-Origin-Opener-Policy", "same-origin")
    response.headers.setdefault("Content-Security-Policy", CSP_POLICY)
    if path.startswith("/api/") or path in {"/cp-7x2", "/checkout"}:
        response.headers["Cache-Control"] = "no-store, max-age=0"
    return response


app.mount("/static", StaticFiles(directory=str(STATIC_DIR)), name="static")


class RegisterCredentials(BaseModel):
    username: str = Field(..., min_length=3, max_length=24)
    email: str = Field(..., min_length=5, max_length=120)
    password: str = Field(..., min_length=6, max_length=64)
    referral_code: str = Field(default="", max_length=96)


class LoginCredentials(BaseModel):
    username: str = Field(..., min_length=1, max_length=120)
    password: str = Field(..., min_length=1, max_length=72)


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
    referral_code: str = ""
    referral_link: str = ""
    referrals_count: int = 0
    referrals_rewarded: int = 0
    message: str
    subscription: SubscriptionStatus = Field(default_factory=SubscriptionStatus)


class SessionTokenRequest(BaseModel):
    token: str = Field(..., min_length=8, max_length=256)


def _validate_registration(username_raw: str, email_raw: str, password: str) -> tuple[str, str]:
    username = _clean_text(username_raw)
    if not USERNAME_RE.fullmatch(username):
        raise HTTPException(
            status_code=status.HTTP_400_BAD_REQUEST,
            detail="Логин: 3–24 символа (латиница, цифры, _, ., -).",
        )
    email = _clean_text(email_raw)
    if len(email) > 120 or not EMAIL_RE.fullmatch(email):
        raise HTTPException(
            status_code=status.HTTP_400_BAD_REQUEST,
            detail="Укажите корректную почту.",
        )
    _validate_password_policy(password)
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
        "SELECT months, COALESCE(days, 0) AS days, created_at FROM subscriptions WHERE username_norm = ? AND COALESCE(revoked, 0) = 0 ORDER BY id ASC",
        (username_norm,),
    ).fetchall()
    end_ts = 0
    for row in rows:
        created = int(row["created_at"] or 0)
        days_val = int(row["days"] or 0)
        dur_days = days_val if days_val > 0 else max(1, int(row["months"] or 1)) * 30
        start_from = max(end_ts, created)
        end_ts = start_from + dur_days * 86400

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
    code = _clean_text(code_raw).upper()
    if not code:
        return "", 0, base_total
    if not PROMO_RE.fullmatch(code):
        raise HTTPException(
            status_code=status.HTTP_400_BAD_REQUEST,
            detail="Промокод: от 3 до 24 латинских символов, цифр, _ или -.",
        )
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
    account: str = Field(..., min_length=3, max_length=120)
    receipt_email: str = Field(..., min_length=5, max_length=120)
    months: int = Field(..., ge=1, le=6)
    promo_code: str = Field(default="", max_length=24)
    referral_code: str = Field(default="", max_length=96)
    source: str = Field(default="", max_length=16)
    theme: str = Field(default="", max_length=24)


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
    if host in {"127.0.0.1", "localhost", "testserver"}:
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
    """Verify YooKassa payment object matches order amount/metadata and grant Pro + referral reward idempotently."""
    if str(payment_obj.get("status") or "").lower() != "succeeded" or not bool(
        payment_obj.get("paid")
    ):
        return False

    payment_id = str(payment_obj.get("id") or "").strip()
    stored_pid = str(order_row["yookassa_payment_id"] or "").strip()
    if stored_pid and payment_id and stored_pid != payment_id:
        return False

    meta_order = str(((payment_obj.get("metadata") or {}).get("order_uuid")) or "").strip()
    if meta_order and meta_order != str(order_row["order_uuid"]):
        return False

    amt = payment_obj.get("amount") or {}
    if str(amt.get("currency") or "").upper() != "RUB":
        return False
    try:
        paid_dec = Decimal(str(amt.get("value"))).quantize(Decimal("0.01"))
    except (InvalidOperation, TypeError, ValueError):
        return False
    if not paid_dec.is_finite():
        return False
    expected_dec = Decimal(int(order_row["amount_rub"])).quantize(Decimal("0.01"))
    if paid_dec != expected_dec:
        return False

    now_ts = int(time.time())
    effective_pid = payment_id or stored_pid
    cur = conn.execute(
        """
        UPDATE payment_orders
        SET status = 'succeeded', paid_at = ?, yookassa_payment_id = COALESCE(NULLIF(?, ''), yookassa_payment_id)
        WHERE order_uuid = ? AND status != 'succeeded'
        """,
        (now_ts, effective_pid, order_row["order_uuid"]),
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
                f"YooKassa {effective_pid}",
                now_ts,
            ),
        )
        # Grant referrer +10 days Pro once per invited user atomically
        ref_row = conn.execute(
            """
            SELECT referrer_norm, COALESCE(NULLIF(reward_days, 0), reward_months * 10, 10) AS bonus_days
            FROM referrals
            WHERE referred_norm = ? AND rewarded = 0
            LIMIT 1
            """,
            (order_row["username_norm"],),
        ).fetchone()
        if ref_row is not None and ref_row["referrer_norm"] != order_row["username_norm"]:
            referrer_user = conn.execute(
                "SELECT username, COALESCE(email, '') AS email, COALESCE(email_norm, '') AS email_norm FROM users WHERE username_norm = ?",
                (ref_row["referrer_norm"],),
            ).fetchone()
            buyer_user = conn.execute(
                "SELECT username, COALESCE(email_norm, '') AS email_norm FROM users WHERE username_norm = ?",
                (order_row["username_norm"],),
            ).fetchone()
            same_account_email = bool(
                referrer_user is not None
                and buyer_user is not None
                and referrer_user["email_norm"]
                and buyer_user["email_norm"]
                and referrer_user["email_norm"] == buyer_user["email_norm"]
            )
            same_receipt_email = bool(
                referrer_user is not None
                and referrer_user["email_norm"]
                and order_row["receipt_email"]
                and referrer_user["email_norm"] == str(order_row["receipt_email"]).strip().lower()
            )
            if referrer_user is not None and not same_account_email and not same_receipt_email:
                upd_ref = conn.execute(
                    """
                    UPDATE referrals
                    SET rewarded = 1, rewarded_at = ?
                    WHERE referred_norm = ? AND rewarded = 0 AND referrer_norm != ?
                    """,
                    (now_ts, order_row["username_norm"], order_row["username_norm"]),
                )
                if upd_ref.rowcount == 1:
                    conn.execute(
                        "UPDATE users SET referral_rewarded = 1 WHERE username_norm = ?",
                        (order_row["username_norm"],),
                    )
                    buyer_disp = buyer_user["username"] if buyer_user else order_row["username_norm"]
                    bonus_days = max(1, int(ref_row["bonus_days"] or 10))
                    conn.execute(
                        """
                        INSERT INTO subscriptions (username_norm, months, days, amount_rub, method, receipt_email, promo_code, revoked, note, created_at)
                        VALUES (?, 0, ?, 0, 'referral', ?, '', 0, ?, ?)
                        """,
                        (
                            ref_row["referrer_norm"],
                            bonus_days,
                            referrer_user["email"],
                            f"Реферальный бонус за {buyer_disp} (+{bonus_days} дн.)",
                            now_ts,
                        ),
                    )
            else:
                conn.execute(
                    "DELETE FROM referrals WHERE referred_norm = ? AND rewarded = 0",
                    (order_row["username_norm"],),
                )
        return True
    return False


def _reconcile_user_pending_payments(conn: sqlite3.Connection, username_norm: str) -> None:
    """Best-effort sync of recent pending YooKassa orders even if user closed browser return tab."""
    shop_id, secret_key = _yookassa_credentials()
    if not shop_id or not secret_key:
        return
    now_wall = int(time.time())
    pending = conn.execute(
        """
        SELECT * FROM payment_orders
        WHERE username_norm = ?
          AND status = 'pending'
          AND yookassa_payment_id IS NOT NULL
          AND yookassa_payment_id != ''
          AND created_at >= ?
        ORDER BY id DESC
        LIMIT 3
        """,
        (username_norm, now_wall - 86400),
    ).fetchall()
    now_mono = time.monotonic()
    for order_row in pending:
        ouid = order_row["order_uuid"]
        last_sync = _PENDING_ORDER_SYNC_TS.get(ouid, 0.0)
        if now_mono - last_sync < 12.0:
            continue
        _PENDING_ORDER_SYNC_TS[ouid] = now_mono
        pid = str(order_row["yookassa_payment_id"] or "").strip()
        if not YOOKASSA_ID_RE.fullmatch(pid):
            continue
        try:
            yk_obj = _yookassa_request("GET", f"/payments/{pid}")
        except (_YooKassaApiError, HTTPException):
            continue
        yk_status = str(yk_obj.get("status") or "").lower()
        if yk_status == "succeeded" and yk_obj.get("paid"):
            with tx_immediate(conn):
                fresh_row = conn.execute(
                    "SELECT * FROM payment_orders WHERE order_uuid = ?", (ouid,)
                ).fetchone()
                if fresh_row is not None:
                    _finalize_paid_order(conn, fresh_row, yk_obj)
        elif yk_status == "canceled":
            with tx_immediate(conn):
                conn.execute(
                    "UPDATE payment_orders SET status = 'canceled' WHERE order_uuid = ? AND status = 'pending'",
                    (ouid,),
                )


def _lookup_client_session(conn: sqlite3.Connection, raw_token: str) -> sqlite3.Row | None:
    now_ts = int(time.time())
    tok_hash = _hash_token(raw_token)
    with tx_immediate(conn):
        conn.execute("DELETE FROM client_sessions WHERE expires_at <= ?", (now_ts,))
    row = conn.execute(
        """
        SELECT u.username, u.username_norm, COALESCE(u.email, '') AS email, s.token AS stored_token
        FROM client_sessions s
        JOIN users u ON u.username_norm = s.username_norm
        WHERE (s.token = ? OR s.token = ?) AND s.expires_at > ?
        """,
        (tok_hash, raw_token, now_ts),
    ).fetchone()
    if row is not None and row["stored_token"] == raw_token:
        # Seamless upgrade of legacy unhashed session tokens
        with tx_immediate(conn):
            conn.execute(
                "UPDATE client_sessions SET token = ? WHERE token = ?",
                (tok_hash, raw_token),
            )
    return row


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


def _resolve_latest_github_tag_html() -> dict | None:
    """Fallback when api.github.com hits CGNAT 403 rate limits: follow /releases/latest redirect."""
    latest_page = f"https://github.com/{GITHUB_RELEASES_REPO}/releases/latest"
    req = urllib.request.Request(
        latest_page,
        method="HEAD",
        headers={"User-Agent": "DotaBooster-Web/1.0"},
    )
    try:
        with urllib.request.urlopen(req, timeout=5.0) as resp:
            final_url = str(resp.geturl() or "")
    except (urllib.error.URLError, TimeoutError, OSError):
        return None
    if "/releases/tag/" not in final_url:
        return None
    tag = final_url.rsplit("/releases/tag/", 1)[-1].split("?", 1)[0].strip()
    if not tag or len(tag) > 32:
        return None
    return {
        "ok": True,
        "version": tag,
        "asset_name": "DotaBooster.exe",
        "download_url": f"https://github.com/{GITHUB_RELEASES_REPO}/releases/download/{tag}/DotaBooster.exe",
        "mirror_url": "/download?proxy=1",
        "published_at": "",
        "source": "github_tag_fallback",
    }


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
    payload = None
    try:
        with urllib.request.urlopen(req, timeout=5.0) as resp:
            if resp.status == 200:
                payload = json.loads(resp.read().decode("utf-8"))
    except (urllib.error.URLError, TimeoutError, json.JSONDecodeError, OSError):
        payload = None

    if not isinstance(payload, dict):
        tag_info = _resolve_latest_github_tag_html()
        if tag_info is not None:
            _RELEASE_CACHE["ts"] = now
            _RELEASE_CACHE["data"] = tag_info
            return tag_info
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
        return cached
    info = {
        "ok": True,
        "version": str(payload.get("tag_name") or "").strip(),
        "asset_name": str(exe_asset.get("name") or "DotaBooster.exe"),
        "download_url": str(exe_asset.get("browser_download_url") or ""),
        "mirror_url": "/download?proxy=1",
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
        "version": "local" if exe_path.is_file() else "",
        "asset_name": "DotaBooster.exe",
        "download_url": "/download" if exe_path.is_file() else GITHUB_LATEST_EXE_FALLBACK,
        "mirror_url": "/download?proxy=1",
        "published_at": "",
        "source": "local" if exe_path.is_file() else "github_fallback",
    }


@app.get("/download", include_in_schema=False)
async def download_app(proxy: int = 0):
    exe_path = BASE_DIR.parent / "DotaBooster.exe"
    if exe_path.is_file():
        return FileResponse(
            exe_path,
            filename="DotaBooster.exe",
            media_type="application/octet-stream",
        )
    info = _fetch_latest_github_release()
    target_url = (
        info["download_url"]
        if (info is not None and info.get("download_url"))
        else GITHUB_LATEST_EXE_FALLBACK
    )
    if proxy != 1:
        return RedirectResponse(url=target_url, status_code=status.HTTP_302_FOUND)

    # Streaming pass-through relay via dotabooster.online: zero disk storage on the server.
    req = urllib.request.Request(
        target_url,
        headers={
            "Accept": "application/octet-stream, */*",
            "User-Agent": "DotaBooster-Web/1.0",
        },
    )
    try:
        upstream = urllib.request.urlopen(req, timeout=20.0)
    except (urllib.error.URLError, TimeoutError, OSError) as exc:
        raise HTTPException(
            status_code=status.HTTP_502_BAD_GATEWAY,
            detail="Не удалось проксировать релиз с GitHub.",
        ) from exc

    if upstream.status < 200 or upstream.status >= 300:
        upstream.close()
        raise HTTPException(
            status_code=status.HTTP_502_BAD_GATEWAY,
            detail="Релиз временно недоступен.",
        )

    headers = {
        "Content-Disposition": 'attachment; filename="DotaBooster.exe"',
        "Cache-Control": "no-store",
    }
    content_len = upstream.headers.get("Content-Length")
    if content_len and content_len.isdigit():
        headers["Content-Length"] = content_len

    def _chunk_iter():
        try:
            while True:
                chunk = upstream.read(65536)
                if not chunk:
                    break
                yield chunk
        finally:
            upstream.close()

    return StreamingResponse(
        _chunk_iter(),
        media_type="application/octet-stream",
        headers=headers,
    )


@app.get("/api/health")
async def health() -> dict[str, str]:
    return {"status": "ok"}


@app.get("/api/promo", response_model=PromoCheckResponse)
async def check_promo(request: Request, code: str = "", months: int = 1) -> PromoCheckResponse:
    init_db()
    _check_rate_limit("promo", request, limit=25, window_sec=300)
    period = PRO_PERIOD_PRICING.get(months)
    if period is None:
        raise HTTPException(
            status_code=status.HTTP_400_BAD_REQUEST,
            detail="Доступны периоды 1, 3 или 6 месяцев.",
        )
    if not _clean_text(code):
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
async def get_user_subscription(request: Request, username: str = "") -> dict:
    init_db()
    ident = _clean_text(username)[:120].lower()
    if not ident:
        raise HTTPException(
            status_code=status.HTTP_400_BAD_REQUEST,
            detail="Не указан аккаунт.",
        )
    base = _public_base_url(request)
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
        _reconcile_user_pending_payments(conn, row["username_norm"])
        sub = _get_user_subscription(conn, row["username_norm"])
        ref_code, ref_count, ref_rewarded = _user_referral_stats(conn, row["username_norm"])
    return {
        "ok": True,
        "username": row["username"],
        "referral_code": ref_code,
        "referral_link": _build_referral_link(ref_code, base),
        "referrals_count": ref_count,
        "referrals_rewarded": ref_rewarded,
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
            "summary": "Все функции оверлея, аналитика драфта и кастомизация профиля.",
            "periods": [
                {"months": 1, "label": "1 мес", "monthly": 299, "total": 299, "note": "Оплата за 1 месяц"},
                {"months": 3, "label": "3 мес", "monthly": 249, "total": 747, "note": "747 ₽ за 3 месяца (−17%)"},
                {"months": 6, "label": "6 мес", "monthly": 199, "total": 1194, "note": "1 194 ₽ за 6 месяцев (−33%)"},
            ],
            "features": list(PRO_FEATURES),
        },
    ]


@app.post("/api/register", response_model=AuthResponse, status_code=status.HTTP_201_CREATED)
async def register(request: Request, payload: RegisterCredentials) -> AuthResponse:
    init_db()
    _check_rate_limit("register", request, limit=10, window_sec=600)
    username, email = _validate_registration(payload.username, payload.email, payload.password)
    username_norm = username.lower()
    email_norm = email.lower()
    pw_hash = bcrypt.hashpw(payload.password.encode("utf-8"), bcrypt.gensalt()).decode("utf-8")
    now_ts = int(time.time())
    base = _public_base_url(request)

    with contextlib.closing(get_conn()) as conn:
        with tx_immediate(conn):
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
            new_ref_code = _generate_referral_code(conn, username)
            conn.execute(
                """
                INSERT INTO users (username, username_norm, email, email_norm, password_hash, referral_code, created_at)
                VALUES (?, ?, ?, ?, ?, ?, ?)
                """,
                (username, username_norm, email, email_norm, pw_hash, new_ref_code, now_ts),
            )
            if payload.referral_code.strip():
                _attach_referral_if_eligible(
                    conn,
                    username_norm,
                    payload.referral_code,
                    allow_existing_user=False,
                    receipt_email_norm=email_norm,
                )

    return AuthResponse(
        ok=True,
        username=username,
        email=email,
        referral_code=new_ref_code,
        referral_link=_build_referral_link(new_ref_code, base),
        referrals_count=0,
        referrals_rewarded=0,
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
async def login(request: Request, payload: LoginCredentials) -> AuthResponse:
    init_db()
    _check_rate_limit("login", request, limit=15, window_sec=300)
    identifier = _clean_text(payload.username)
    if not identifier or not payload.password or len(payload.password.encode("utf-8")) > 72:
        raise HTTPException(
            status_code=status.HTTP_400_BAD_REQUEST,
            detail="Введите корректный логин и пароль.",
        )
    ident_norm = identifier.lower()
    base = _public_base_url(request)

    with contextlib.closing(get_conn()) as conn:
        row = conn.execute(
            "SELECT username, username_norm, COALESCE(email, '') AS email, password_hash FROM users WHERE username_norm = ? OR email_norm = ?",
            (ident_norm, ident_norm),
        ).fetchone()
        if row is None:
            # Constant-time dummy verify preventing timing user enumeration
            bcrypt.checkpw(payload.password.encode("utf-8"), _DUMMY_BCRYPT_HASH)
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

        _reconcile_user_pending_payments(conn, row["username_norm"])
        sub = _get_user_subscription(conn, row["username_norm"])
        ref_code, ref_count, ref_rewarded = _user_referral_stats(conn, row["username_norm"])

        now_ts = int(time.time())
        session_token = secrets.token_urlsafe(32)
        session_hash = _hash_token(session_token)
        with tx_immediate(conn):
            conn.execute("DELETE FROM client_sessions WHERE expires_at <= ?", (now_ts,))
            conn.execute(
                "INSERT INTO client_sessions (token, username_norm, created_at, expires_at) VALUES (?, ?, ?, ?)",
                (session_hash, row["username_norm"], now_ts, now_ts + CLIENT_SESSION_TTL),
            )

    return AuthResponse(
        ok=True,
        username=row["username"],
        email=row["email"],
        session_token=session_token,
        referral_code=ref_code,
        referral_link=_build_referral_link(ref_code, base),
        referrals_count=ref_count,
        referrals_rewarded=ref_rewarded,
        message="Вход выполнен.",
        subscription=sub,
    )


class ReferralGenerateRequest(BaseModel):
    token: str = Field(..., min_length=8, max_length=256)
    nonce: str = Field(default="", max_length=16)


@app.post("/api/referral/generate")
async def generate_app_referral_token(
    request: Request, payload: ReferralGenerateRequest
) -> dict:
    """Issue a signed, unforgeable <login>-<hash> referral link strictly for an authenticated desktop session."""
    init_db()
    _check_rate_limit("referral_gen", request, limit=25, window_sec=300)
    tok = _clean_text(payload.token)
    if not tok:
        raise HTTPException(
            status_code=status.HTTP_401_UNAUTHORIZED,
            detail="Требуется авторизация в приложении.",
        )
    base = _public_base_url(request)
    with contextlib.closing(get_conn()) as conn:
        row = _lookup_client_session(conn, tok)
        if row is None:
            raise HTTPException(
                status_code=status.HTTP_401_UNAUTHORIZED,
                detail="Сессия истекла. Войдите в приложение заново.",
            )
        with tx_immediate(conn):
            u_ref_row = conn.execute(
                "SELECT COALESCE(referral_code, '') AS referral_code FROM users WHERE username_norm = ?",
                (row["username_norm"],),
            ).fetchone()
            existing_code = str(u_ref_row["referral_code"] if u_ref_row else "").strip()
            if existing_code and _resolve_referrer(conn, existing_code) is not None:
                signed_code = existing_code
            else:
                signed_code = _generate_referral_code(
                    conn, row["username"], _clean_text(payload.nonce)
                )
                conn.execute(
                    "UPDATE users SET referral_code = ? WHERE username_norm = ?",
                    (signed_code, row["username_norm"]),
                )
            _, ref_count, ref_rewarded = _user_referral_stats(conn, row["username_norm"])
    return {
        "ok": True,
        "username": row["username"],
        "referral_code": signed_code,
        "referral_link": _build_referral_link(signed_code, base),
        "referrals_count": ref_count,
        "referrals_rewarded": ref_rewarded,
    }


@app.get("/api/referral/resolve")
async def resolve_referral_info(
    request: Request,
    ref: str = "",
    account: str = "",
    email: str = "",
) -> dict:
    init_db()
    _check_rate_limit("ref_resolve", request, limit=60, window_sec=300)
    with contextlib.closing(get_conn()) as conn:
        is_self, ref_row = _is_self_referral_attempt(
            conn,
            ref,
            target_username_or_email=account,
            target_email=email,
        )
    if ref_row is None:
        return {"ok": True, "valid": False, "referrer": "", "self_referral": False, "message": ""}
    if is_self:
        return {
            "ok": True,
            "valid": False,
            "referrer": ref_row["username"],
            "self_referral": True,
            "message": "Нельзя оплатить подписку по собственной реферальной ссылке.",
        }
    return {
        "ok": True,
        "valid": True,
        "referrer": ref_row["username"],
        "self_referral": False,
        "message": f"Приглашение от {ref_row['username']}",
    }


@app.post("/api/session", response_model=AuthResponse)
async def resume_client_session(request: Request, payload: SessionTokenRequest) -> AuthResponse:
    init_db()
    tok = _clean_text(payload.token)
    if not tok:
        raise HTTPException(
            status_code=status.HTTP_401_UNAUTHORIZED,
            detail="Сохранённая сессия истекла.",
        )
    base = _public_base_url(request)
    with contextlib.closing(get_conn()) as conn:
        row = _lookup_client_session(conn, tok)
        if row is None:
            raise HTTPException(
                status_code=status.HTTP_401_UNAUTHORIZED,
                detail="Сохранённая сессия истекла.",
            )
        _reconcile_user_pending_payments(conn, row["username_norm"])
        sub = _get_user_subscription(conn, row["username_norm"])
        ref_code, ref_count, ref_rewarded = _user_referral_stats(conn, row["username_norm"])
    return AuthResponse(
        ok=True,
        username=row["username"],
        email=row["email"],
        session_token=tok,
        referral_code=ref_code,
        referral_link=_build_referral_link(ref_code, base),
        referrals_count=ref_count,
        referrals_rewarded=ref_rewarded,
        message="Сессия восстановлена.",
        subscription=sub,
    )


@app.post("/api/logout")
async def logout_client_session(payload: SessionTokenRequest) -> dict:
    init_db()
    tok = _clean_text(payload.token)
    if tok:
        tok_hash = _hash_token(tok)
        with contextlib.closing(get_conn()) as conn:
            with tx_immediate(conn):
                conn.execute(
                    "DELETE FROM client_sessions WHERE token = ? OR token = ?",
                    (tok_hash, tok),
                )
    return {"ok": True}


@app.post("/api/checkout", response_model=CheckoutResponse)
async def checkout(request: Request, payload: CheckoutRequest) -> CheckoutResponse:
    init_db()
    _check_rate_limit("checkout", request, limit=15, window_sec=300)
    period = PRO_PERIOD_PRICING.get(payload.months)
    if period is None:
        raise HTTPException(
            status_code=status.HTTP_400_BAD_REQUEST,
            detail="Доступны периоды 1, 3 или 6 месяцев.",
        )

    ident = _clean_text(payload.account)
    if len(ident) < 3 or len(ident) > 120:
        raise HTTPException(
            status_code=status.HTTP_400_BAD_REQUEST,
            detail="Укажите корректный логин или почту аккаунта DotaBooster.",
        )
    ident_norm = ident.lower()
    receipt_email = _clean_text(payload.receipt_email)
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
            """
            SELECT username, username_norm, COALESCE(email_norm, '') AS email_norm,
                   COALESCE(referral_code, '') AS referral_code
            FROM users
            WHERE username_norm = ? OR email_norm = ?
            """,
            (ident_norm, ident_norm),
        ).fetchone()
        if row is None:
            raise HTTPException(
                status_code=status.HTTP_404_NOT_FOUND,
                detail="Аккаунт с таким логином или почтой не найден.",
            )

        raw_ref = payload.referral_code.strip()
        if raw_ref:
            is_self, _ = _is_self_referral_attempt(
                conn,
                raw_ref,
                target_username_or_email=row["username_norm"],
                target_email=receipt_email,
                target_ref_code=row["referral_code"],
            )
            if is_self:
                raise HTTPException(
                    status_code=status.HTTP_400_BAD_REQUEST,
                    detail="Нельзя оплатить подписку по собственной реферальной ссылке.",
                )

        order_uuid = uuid.uuid4().hex
        now_ts = int(time.time())
        with tx_immediate(conn):
            if raw_ref:
                _attach_referral_if_eligible(
                    conn,
                    row["username_norm"],
                    raw_ref,
                    allow_existing_user=True,
                    receipt_email_norm=receipt_email.lower(),
                )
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
    if payload.theme in {"crimson", "midnight", "burgundy", "emerald", "void", "gold"}:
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
            except (_YooKassaApiError, HTTPException) as err2:
                with contextlib.closing(get_conn()) as conn:
                    with tx_immediate(conn):
                        conn.execute(
                            "UPDATE payment_orders SET status = 'failed' WHERE order_uuid = ? AND status = 'pending'",
                            (order_uuid,),
                        )
                detail_msg = err2.message if isinstance(err2, _YooKassaApiError) else err2.detail
                raise HTTPException(
                    status_code=status.HTTP_502_BAD_GATEWAY, detail=detail_msg
                ) from err2
        else:
            with contextlib.closing(get_conn()) as conn:
                with tx_immediate(conn):
                    conn.execute(
                        "UPDATE payment_orders SET status = 'failed' WHERE order_uuid = ? AND status = 'pending'",
                        (order_uuid,),
                    )
            raise HTTPException(
                status_code=status.HTTP_502_BAD_GATEWAY, detail=err.message
            ) from err
    except HTTPException:
        with contextlib.closing(get_conn()) as conn:
            with tx_immediate(conn):
                conn.execute(
                    "UPDATE payment_orders SET status = 'failed' WHERE order_uuid = ? AND status = 'pending'",
                    (order_uuid,),
                )
        raise

    payment_id = str(yk_resp.get("id") or "").strip()
    confirmation_url = str(
        ((yk_resp.get("confirmation") or {}).get("confirmation_url")) or ""
    ).strip()
    if not payment_id or not YOOKASSA_ID_RE.fullmatch(payment_id) or not confirmation_url.startswith("https://"):
        with contextlib.closing(get_conn()) as conn:
            with tx_immediate(conn):
                conn.execute(
                    "UPDATE payment_orders SET status = 'failed' WHERE order_uuid = ? AND status = 'pending'",
                    (order_uuid,),
                )
        raise HTTPException(
            status_code=status.HTTP_502_BAD_GATEWAY,
            detail="ЮKassa не вернула корректную ссылку на оплату.",
        )

    with contextlib.closing(get_conn()) as conn:
        with tx_immediate(conn):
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
    order_uuid = _clean_text(order).lower()
    if not ORDER_UUID_RE.fullmatch(order_uuid):
        raise HTTPException(
            status_code=status.HTTP_400_BAD_REQUEST,
            detail="Некорректный идентификатор заказа.",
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
        pid = str(row["yookassa_payment_id"] or "").strip()
        if current_status == "pending" and pid and YOOKASSA_ID_RE.fullmatch(pid):
            shop_id, secret_key = _yookassa_credentials()
            if shop_id and secret_key:
                try:
                    yk_obj = _yookassa_request("GET", f"/payments/{pid}")
                    yk_status = str(yk_obj.get("status") or "").lower()
                    if yk_status == "succeeded" and yk_obj.get("paid"):
                        with tx_immediate(conn):
                            fresh = conn.execute(
                                "SELECT * FROM payment_orders WHERE order_uuid = ?",
                                (order_uuid,),
                            ).fetchone()
                            if fresh is not None:
                                _finalize_paid_order(conn, fresh, yk_obj)
                            final_row = conn.execute(
                                "SELECT status FROM payment_orders WHERE order_uuid = ?",
                                (order_uuid,),
                            ).fetchone()
                            current_status = str((final_row or row)["status"])
                    elif yk_status == "canceled":
                        with tx_immediate(conn):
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
    elif current_status == "failed":
        msg = "Не удалось создать платёж в ЮKassa. Попробуйте оформить заново."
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
    payment_id = _clean_text(str(obj.get("id") or ""))
    order_uuid = _clean_text(str((obj.get("metadata") or {}).get("order_uuid") or "")).lower()
    if not payment_id or not YOOKASSA_ID_RE.fullmatch(payment_id):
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
    v_order_uuid = _clean_text(str((verified.get("metadata") or {}).get("order_uuid") or order_uuid)).lower()

    with contextlib.closing(get_conn()) as conn:
        with tx_immediate(conn):
            row = conn.execute(
                "SELECT * FROM payment_orders WHERE yookassa_payment_id = ? OR order_uuid = ? LIMIT 1",
                (payment_id, v_order_uuid),
            ).fetchone()
            if row is None:
                return {"ok": True}
            if v_status == "succeeded" and verified.get("paid"):
                _finalize_paid_order(conn, row, verified)
            elif v_status == "canceled" and row["status"] == "pending":
                conn.execute(
                    "UPDATE payment_orders SET status = 'canceled' WHERE order_uuid = ? AND status = 'pending'",
                    (row["order_uuid"],),
                )

    return {"ok": True}


def _extract_admin_token(request: Request) -> tuple[str, bool]:
    cookie_tok = request.cookies.get(ADMIN_COOKIE_NAME, "").strip()
    if cookie_tok:
        return cookie_tok, True
    auth_hdr = request.headers.get("Authorization", "").strip()
    if auth_hdr.lower().startswith("bearer "):
        return auth_hdr[7:].strip(), False
    return request.headers.get("X-Admin-Token", "").strip(), False


def _enforce_same_origin_csrf(request: Request) -> None:
    """Validate Origin / Referer host for cookie-authenticated mutating admin requests."""
    if request.method in {"GET", "HEAD", "OPTIONS"}:
        return
    origin = (request.headers.get("origin") or "").strip()
    referer = (request.headers.get("referer") or "").strip()
    expected_hosts = {
        (request.headers.get("host") or "").split(":")[0].lower(),
        (urllib.parse.urlparse(SITE_URL).hostname or "").lower(),
        "127.0.0.1",
        "localhost",
        "testserver",
    } - {""}
    for candidate in (origin, referer):
        if not candidate:
            continue
        parsed_host = (urllib.parse.urlparse(candidate).hostname or "").lower()
        if parsed_host not in expected_hosts:
            raise HTTPException(
                status_code=status.HTTP_403_FORBIDDEN,
                detail="Запрос отклонён проверкой источника (CSRF).",
            )


def _require_admin(request: Request, conn: sqlite3.Connection) -> sqlite3.Row:
    token, via_cookie = _extract_admin_token(request)
    if not token:
        raise HTTPException(
            status_code=status.HTTP_401_UNAUTHORIZED,
            detail="Требуется авторизация администратора.",
        )
    if via_cookie:
        _enforce_same_origin_csrf(request)
    now_ts = int(time.time())
    tok_hash = _hash_token(token)
    with tx_immediate(conn):
        conn.execute("DELETE FROM admin_sessions WHERE expires_at <= ?", (now_ts,))
    row = conn.execute(
        """
        SELECT u.id, u.username, u.username_norm, COALESCE(u.email, '') AS email
        FROM admin_sessions s
        JOIN users u ON u.username_norm = s.username_norm
        WHERE (s.token = ? OR s.token = ?) AND s.expires_at > ? AND COALESCE(u.is_admin, 0) = 1
        """,
        (tok_hash, token, now_ts),
    ).fetchone()
    if row is None:
        raise HTTPException(
            status_code=status.HTTP_401_UNAUTHORIZED,
            detail="Сессия администратора истекла.",
        )
    return row


class AdminCreateUserRequest(BaseModel):
    username: str = Field(..., min_length=3, max_length=24)
    email: str = Field(..., min_length=5, max_length=120)
    password: str = Field(..., min_length=6, max_length=64)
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
    code: str = Field(..., min_length=3, max_length=24)
    discount_pct: int = Field(..., ge=1, le=90)


@app.post("/api/admin/login")
async def admin_login(request: Request, payload: LoginCredentials, response: Response) -> dict:
    init_db()
    _check_rate_limit("admin_login", request, limit=8, window_sec=600)
    ident_norm = _clean_text(payload.username).lower()
    if not ident_norm or not payload.password or len(payload.password.encode("utf-8")) > 72:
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
        if row is None:
            bcrypt.checkpw(payload.password.encode("utf-8"), _DUMMY_BCRYPT_HASH)
            raise HTTPException(
                status_code=status.HTTP_401_UNAUTHORIZED,
                detail="Неверный логин или пароль.",
            )
        if not bcrypt.checkpw(payload.password.encode("utf-8"), row["password_hash"].encode("utf-8")):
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
        tok_hash = _hash_token(token)
        with tx_immediate(conn):
            conn.execute("DELETE FROM admin_sessions WHERE expires_at <= ?", (now_ts,))
            conn.execute(
                "INSERT INTO admin_sessions (token, username_norm, created_at, expires_at) VALUES (?, ?, ?, ?)",
                (tok_hash, row["username_norm"], now_ts, now_ts + ADMIN_SESSION_TTL),
            )
    is_https = _is_https_request(request)
    response.set_cookie(
        key=ADMIN_COOKIE_NAME,
        value=token,
        max_age=ADMIN_SESSION_TTL,
        path="/",
        httponly=True,
        secure=is_https,
        samesite="strict",
    )
    return {
        "ok": True,
        "username": row["username"],
        "email": row["email"],
    }


@app.post("/api/admin/logout")
async def admin_logout(request: Request, response: Response) -> dict:
    init_db()
    token, via_cookie = _extract_admin_token(request)
    if via_cookie:
        _enforce_same_origin_csrf(request)
    if token:
        tok_hash = _hash_token(token)
        with contextlib.closing(get_conn()) as conn:
            with tx_immediate(conn):
                conn.execute(
                    "DELETE FROM admin_sessions WHERE token = ? OR token = ?",
                    (tok_hash, token),
                )
    response.delete_cookie(
        key=ADMIN_COOKIE_NAME,
        path="/",
        httponly=True,
        secure=_is_https_request(request),
        samesite="strict",
    )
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
    search = _clean_text(q)[:64].lower()
    now_ts = int(time.time())
    with contextlib.closing(get_conn()) as conn:
        _require_admin(request, conn)
        all_users = conn.execute(
            """
            SELECT id, username, username_norm, COALESCE(email, '') AS email,
                   COALESCE(is_admin, 0) AS is_admin, COALESCE(referral_code, '') AS referral_code,
                   COALESCE(referred_by, '') AS referred_by, created_at
            FROM users
            ORDER BY id ASC
            """
        ).fetchall()

        users_out = []
        pro_count = 0
        for u in all_users:
            sub = _get_user_subscription(conn, u["username_norm"])
            if sub.active:
                pro_count += 1
            ref_code, ref_count, ref_rewarded = _user_referral_stats(conn, u["username_norm"])
            if (
                search
                and search not in u["username_norm"]
                and search not in u["email"].lower()
                and search not in ref_code.lower()
            ):
                continue
            users_out.append(
                {
                    "id": u["id"],
                    "username": u["username"],
                    "email": u["email"],
                    "is_admin": bool(u["is_admin"]),
                    "referral_code": ref_code,
                    "referred_by": u["referred_by"],
                    "referrals_count": ref_count,
                    "referrals_rewarded": ref_rewarded,
                    "created_at": u["created_at"],
                    "subscription": sub.model_dump(),
                }
            )

        sub_rows = conn.execute(
            """
            SELECT s.id, COALESCE(u.username, s.username_norm) AS username, s.username_norm,
                   s.months, COALESCE(s.days, 0) AS days, s.amount_rub, s.method,
                   COALESCE(s.receipt_email, '') AS receipt_email,
                   COALESCE(s.promo_code, '') AS promo_code, COALESCE(s.revoked, 0) AS revoked,
                   COALESCE(s.note, '') AS note, s.created_at
            FROM subscriptions s
            LEFT JOIN users u ON u.username_norm = s.username_norm
            ORDER BY s.id ASC
            LIMIT 200
            """
        ).fetchall()

        subs_out = []
        active_subs = 0
        for s in sub_rows:
            revoked = bool(s["revoked"])
            days_val = int(s["days"] or 0)
            dur_days = days_val if days_val > 0 else max(1, int(s["months"] or 1)) * 30
            expires_at = int(s["created_at"]) + dur_days * 86400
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
                    "days": days_val,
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
            "SELECT code, discount_pct, active, created_at FROM promo_codes ORDER BY created_at ASC, code ASC"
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

        alert_rows = conn.execute(
            """
            SELECT id, username, contact, category, title, description, screenshots_json, app_version, status, created_at
            FROM support_alerts
            ORDER BY id ASC
            LIMIT 200
            """
        ).fetchall()
        alerts_out = []
        for a in alert_rows:
            try:
                shots = json.loads(a["screenshots_json"] or "[]")
                if not isinstance(shots, list):
                    shots = []
            except Exception:
                shots = []
            text_blob = f"{a['username']} {a['contact']} {a['category']} {a['title']} {a['description']}".lower()
            if search and search not in text_blob:
                continue
            alerts_out.append(
                {
                    "id": a["id"],
                    "username": a["username"],
                    "contact": a["contact"],
                    "category": a["category"],
                    "title": a["title"],
                    "description": a["description"],
                    "screenshots": shots,
                    "app_version": a["app_version"],
                    "status": a["status"],
                    "created_at": a["created_at"],
                }
            )
        open_alerts = sum(1 for r in alert_rows if str(r["status"]) != "resolved")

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
            "total_alerts": len(alert_rows),
            "open_alerts": open_alerts,
        },
        "users": users_out,
        "subscriptions": subs_out,
        "promos": promos_out,
        "alerts": alerts_out,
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
        with tx_immediate(conn):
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
            ref_code = _generate_referral_code(conn, username)
            conn.execute(
                """
                INSERT INTO users (username, username_norm, email, email_norm, password_hash, is_admin, referral_code, created_at)
                VALUES (?, ?, ?, ?, ?, ?, ?, ?)
                """,
                (username, username_norm, email, email_norm, pw_hash, 1 if payload.is_admin else 0, ref_code, now_ts),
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
    target_norm = _clean_text(username).lower()
    if not target_norm:
        raise HTTPException(status_code=status.HTTP_400_BAD_REQUEST, detail="Не указан пользователь.")
    now_ts = int(time.time())
    with contextlib.closing(get_conn()) as conn:
        admin_user = _require_admin(request, conn)
        row = conn.execute(
            "SELECT username, username_norm, COALESCE(email, '') AS email FROM users WHERE username_norm = ?",
            (target_norm,),
        ).fetchone()
        if row is None:
            raise HTTPException(status_code=status.HTTP_404_NOT_FOUND, detail="Пользователь не найден.")
        note = _clean_text(payload.note)[:120] or f"Выдано админом ({admin_user['username']})"
        with tx_immediate(conn):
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
    target_norm = _clean_text(username).lower()
    with contextlib.closing(get_conn()) as conn:
        _require_admin(request, conn)
        row = conn.execute(
            "SELECT username, username_norm FROM users WHERE username_norm = ?",
            (target_norm,),
        ).fetchone()
        if row is None:
            raise HTTPException(status_code=status.HTTP_404_NOT_FOUND, detail="Пользователь не найден.")
        with tx_immediate(conn):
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
    target_norm = _clean_text(username).lower()
    with contextlib.closing(get_conn()) as conn:
        admin_user = _require_admin(request, conn)
        if target_norm == admin_user["username_norm"] and not payload.is_admin:
            raise HTTPException(
                status_code=status.HTTP_400_BAD_REQUEST,
                detail="Нельзя снять права администратора со своей учётной записи.",
            )
        with tx_immediate(conn):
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
    _validate_password_policy(payload.password)
    target_norm = _clean_text(username).lower()
    pw_hash = bcrypt.hashpw(payload.password.encode("utf-8"), bcrypt.gensalt()).decode("utf-8")
    with contextlib.closing(get_conn()) as conn:
        _require_admin(request, conn)
        with tx_immediate(conn):
            res = conn.execute(
                "UPDATE users SET password_hash = ? WHERE username_norm = ?",
                (pw_hash, target_norm),
            )
            if res.rowcount == 0:
                raise HTTPException(status_code=status.HTTP_404_NOT_FOUND, detail="Пользователь не найден.")
            # Invalidate old sessions when password changes
            conn.execute("DELETE FROM client_sessions WHERE username_norm = ?", (target_norm,))
            conn.execute("DELETE FROM admin_sessions WHERE username_norm = ?", (target_norm,))
    return {"ok": True}


@app.delete("/api/admin/users/{username}")
async def admin_delete_user(username: str, request: Request) -> dict:
    init_db()
    target_norm = _clean_text(username).lower()
    with contextlib.closing(get_conn()) as conn:
        admin_user = _require_admin(request, conn)
        if target_norm == admin_user["username_norm"]:
            raise HTTPException(
                status_code=status.HTTP_400_BAD_REQUEST,
                detail="Нельзя удалить текущую учётную запись администратора.",
            )
        with tx_immediate(conn):
            res = conn.execute("DELETE FROM users WHERE username_norm = ?", (target_norm,))
            if res.rowcount == 0:
                raise HTTPException(status_code=status.HTTP_404_NOT_FOUND, detail="Пользователь не найден.")
            conn.execute("DELETE FROM subscriptions WHERE username_norm = ?", (target_norm,))
            conn.execute("DELETE FROM admin_sessions WHERE username_norm = ?", (target_norm,))
            conn.execute("DELETE FROM client_sessions WHERE username_norm = ?", (target_norm,))
            conn.execute(
                "DELETE FROM referrals WHERE referrer_norm = ? OR referred_norm = ?",
                (target_norm, target_norm),
            )
    return {"ok": True}


@app.post("/api/admin/promos")
async def admin_upsert_promo(request: Request, payload: AdminPromoRequest) -> dict:
    init_db()
    code = _clean_text(payload.code).upper()
    if not PROMO_RE.fullmatch(code):
        raise HTTPException(
            status_code=status.HTTP_400_BAD_REQUEST,
            detail="Код промокода: 3–24 латинских символа, цифры, _ или -.",
        )
    now_ts = int(time.time())
    with contextlib.closing(get_conn()) as conn:
        _require_admin(request, conn)
        with tx_immediate(conn):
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
    norm_code = _clean_text(code).upper()
    with contextlib.closing(get_conn()) as conn:
        _require_admin(request, conn)
        row = conn.execute(
            "SELECT active FROM promo_codes WHERE code = ?", (norm_code,)
        ).fetchone()
        if row is None:
            raise HTTPException(status_code=status.HTTP_404_NOT_FOUND, detail="Промокод не найден.")
        next_active = 0 if int(row["active"]) else 1
        with tx_immediate(conn):
            conn.execute(
                "UPDATE promo_codes SET active = ? WHERE code = ?",
                (next_active, norm_code),
            )
    return {"ok": True, "active": bool(next_active)}


class SupportAlertRequest(BaseModel):
    username: str = Field(default="", max_length=64)
    contact: str = Field(default="", max_length=120)
    category: str = Field(default="Оверлей в игре", max_length=64)
    title: str = Field(..., min_length=3, max_length=120)
    description: str = Field(..., min_length=5, max_length=2000)
    screenshots: list[str] = Field(default_factory=list, max_length=4)
    app_version: str = Field(default="", max_length=24)


class AdminAlertStatusRequest(BaseModel):
    status: str = Field(..., min_length=1, max_length=24)


def _validate_screenshot_data_url(raw_shot: str) -> str:
    s = (raw_shot or "").strip()
    if "," not in s:
        raise HTTPException(
            status_code=status.HTTP_400_BAD_REQUEST,
            detail="Недопустимый формат изображения.",
        )
    header, b64_part = s.split(",", 1)
    if header not in {
        "data:image/jpeg;base64",
        "data:image/webp;base64",
        "data:image/png;base64",
    }:
        raise HTTPException(
            status_code=status.HTTP_400_BAD_REQUEST,
            detail="Допустимы только PNG, JPEG и WEBP изображения.",
        )
    if len(s) > 480_000:
        raise HTTPException(
            status_code=status.HTTP_400_BAD_REQUEST,
            detail="Один из скриншотов превышает допустимый размер.",
        )
    try:
        decoded = base64.b64decode(b64_part, validate=True)
    except Exception as exc:
        raise HTTPException(
            status_code=status.HTTP_400_BAD_REQUEST,
            detail="Повреждённые данные изображения.",
        ) from exc
    if not decoded or len(decoded) > MAX_SCREENSHOT_RAW_BYTES:
        raise HTTPException(
            status_code=status.HTTP_400_BAD_REQUEST,
            detail="Недопустимый размер изображения.",
        )
    valid_magic = (
        decoded.startswith(b"\xff\xd8\xff")
        or decoded.startswith(b"\x89PNG\r\n\x1a\n")
        or (len(decoded) >= 12 and decoded[:4] == b"RIFF" and decoded[8:12] == b"WEBP")
    )
    if not valid_magic:
        raise HTTPException(
            status_code=status.HTTP_400_BAD_REQUEST,
            detail="Файл не является корректным изображением PNG/JPEG/WEBP.",
        )
    return s


@app.post("/api/support/alerts", status_code=status.HTTP_201_CREATED)
async def create_support_alert(request: Request, payload: SupportAlertRequest) -> dict:
    init_db()
    _check_rate_limit("support", request, limit=8, window_sec=600)
    title = _clean_text(payload.title)
    description = _clean_text(payload.description, multiline=True)
    category = _clean_text(payload.category) or "Другое"
    if category not in ALLOWED_SUPPORT_CATEGORIES:
        raise HTTPException(
            status_code=status.HTTP_400_BAD_REQUEST,
            detail="Выберите раздел из списка.",
        )
    if len(title) < 3 or len(title) > 120:
        raise HTTPException(
            status_code=status.HTTP_400_BAD_REQUEST,
            detail="Заголовок проблемы: от 3 до 120 символов.",
        )
    if len(description) < 5 or len(description) > 2000:
        raise HTTPException(
            status_code=status.HTTP_400_BAD_REQUEST,
            detail="Подробное описание: от 5 до 2000 символов.",
        )

    valid_shots: list[str] = []
    for raw_shot in payload.screenshots[:4]:
        if not (raw_shot or "").strip():
            continue
        valid_shots.append(_validate_screenshot_data_url(raw_shot))

    now_ts = int(time.time())
    with contextlib.closing(get_conn()) as conn:
        with tx_immediate(conn):
            cur = conn.execute(
                """
                INSERT INTO support_alerts (username, contact, category, title, description, screenshots_json, app_version, status, created_at)
                VALUES (?, ?, ?, ?, ?, ?, ?, 'new', ?)
                """,
                (
                    _clean_text(payload.username)[:64],
                    _clean_text(payload.contact)[:120],
                    category[:64],
                    title,
                    description,
                    json.dumps(valid_shots, ensure_ascii=False),
                    _clean_text(payload.app_version)[:24],
                    now_ts,
                ),
            )
            alert_id = int(cur.lastrowid or 0)
    return {
        "ok": True,
        "id": alert_id,
        "message": "Заявка отправлена в службу поддержки DotaBooster.",
    }


def _support_status_label(raw_status: str) -> str:
    s = _clean_text(raw_status).lower()
    if s == "resolved":
        return "Решён"
    if s == "in_progress":
        return "В работе"
    if s in ("", "new"):
        return "Новый"
    return _clean_text(raw_status) or "Новый"


@app.post("/api/support/my-alerts")
async def list_my_support_alerts(
    request: Request, payload: SessionTokenRequest
) -> dict:
    init_db()
    _check_rate_limit("support_list", request, limit=60, window_sec=300)
    tok = _clean_text(payload.token)
    if not tok:
        raise HTTPException(
            status_code=status.HTTP_401_UNAUTHORIZED,
            detail="Требуется авторизация в приложении.",
        )
    with contextlib.closing(get_conn()) as conn:
        row = _lookup_client_session(conn, tok)
        if row is None:
            raise HTTPException(
                status_code=status.HTTP_401_UNAUTHORIZED,
                detail="Сессия истекла. Войдите в приложение заново.",
            )
        rows = conn.execute(
            """
            SELECT id, category, title, description, screenshots_json, status, created_at
            FROM support_alerts
            WHERE LOWER(TRIM(username)) = ?
            ORDER BY id DESC
            LIMIT 50
            """,
            (row["username_norm"],),
        ).fetchall()
    items = []
    for a in rows:
        try:
            shots = json.loads(a["screenshots_json"] or "[]")
            shots_cnt = len(shots) if isinstance(shots, list) else 0
        except Exception:
            shots_cnt = 0
        raw_st = str(a["status"] or "new")
        items.append(
            {
                "id": int(a["id"]),
                "category": str(a["category"] or ""),
                "title": str(a["title"] or ""),
                "description": str(a["description"] or ""),
                "status": raw_st,
                "status_label": _support_status_label(raw_st),
                "screenshots_count": shots_cnt,
                "created_at": int(a["created_at"] or 0),
            }
        )
    return {"ok": True, "alerts": items}


@app.post("/api/admin/alerts/{alert_id}/status")
async def admin_set_alert_status(
    alert_id: int, request: Request, payload: AdminAlertStatusRequest
) -> dict:
    init_db()
    next_status = _clean_text(payload.status).lower()
    if next_status not in {"new", "in_progress", "resolved"}:
        raise HTTPException(
            status_code=status.HTTP_400_BAD_REQUEST,
            detail="Допустимые статусы: new, in_progress, resolved.",
        )
    with contextlib.closing(get_conn()) as conn:
        _require_admin(request, conn)
        with tx_immediate(conn):
            res = conn.execute(
                "UPDATE support_alerts SET status = ? WHERE id = ?",
                (next_status, alert_id),
            )
            if res.rowcount == 0:
                raise HTTPException(status_code=status.HTTP_404_NOT_FOUND, detail="Алерт не найден.")
    return {"ok": True, "status": next_status}


@app.delete("/api/admin/alerts/{alert_id}")
async def admin_delete_alert(alert_id: int, request: Request) -> dict:
    init_db()
    with contextlib.closing(get_conn()) as conn:
        _require_admin(request, conn)
        with tx_immediate(conn):
            res = conn.execute("DELETE FROM support_alerts WHERE id = ?", (alert_id,))
            if res.rowcount == 0:
                raise HTTPException(status_code=status.HTTP_404_NOT_FOUND, detail="Алерт не найден.")
    return {"ok": True}


@app.delete("/api/admin/promos/{code}")
async def admin_delete_promo(code: str, request: Request) -> dict:
    init_db()
    norm_code = _clean_text(code).upper()
    with contextlib.closing(get_conn()) as conn:
        _require_admin(request, conn)
        with tx_immediate(conn):
            res = conn.execute("DELETE FROM promo_codes WHERE code = ?", (norm_code,))
            if res.rowcount == 0:
                raise HTTPException(status_code=status.HTTP_404_NOT_FOUND, detail="Промокод не найден.")
    return {"ok": True}


if __name__ == "__main__":
    import uvicorn

    host = os.environ.get("HOST", "0.0.0.0")
    port = int(os.environ.get("PORT", "8000"))
    uvicorn.run(app, host=host, port=port)
