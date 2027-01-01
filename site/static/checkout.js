const THEMES = ["crimson", "midnight", "burgundy", "emerald", "void", "gold"];
const params = new URLSearchParams(window.location.search);
const requestedTheme = (params.get("theme") || "").toLowerCase();
if (THEMES.includes(requestedTheme)) {
  document.documentElement.setAttribute("data-theme", requestedTheme);
}

const sourceParam = params.get("source") || "";
const autoAccount = (params.get("account") || "").trim().slice(0, 120);
const autoEmail = (params.get("email") || "").trim().slice(0, 120);
const fromApp = sourceParam === "app" && autoAccount.length > 0;

const REF_CODE_REGEX = /^[A-Za-z0-9_.-]{3,24}-[0-9a-fA-F]{20}$/;
function normalizeRefCode(raw) {
  const s = (raw || "").trim();
  if (!REF_CODE_REGEX.test(s)) return "";
  const idx = s.lastIndexOf("-");
  return s.slice(0, idx) + "-" + s.slice(idx + 1).toLowerCase();
}
const hasUrlRef = Boolean(normalizeRefCode(params.get("ref")));

function readSavedRef() {
  const fromUrl = normalizeRefCode(params.get("ref"));
  if (fromUrl) {
    try { window.localStorage.setItem("db_ref_code", fromUrl); } catch {}
    return fromUrl;
  }
  try {
    return normalizeRefCode(window.localStorage.getItem("db_ref_code"));
  } catch {
    return "";
  }
}
let activeRefCode = readSavedRef();

const backLink = document.getElementById("back-link");
function syncBackLink() {
  const backParams = new URLSearchParams({ tab: "pricing" });
  if (THEMES.includes(requestedTheme)) backParams.set("theme", requestedTheme);
  if (activeRefCode) backParams.set("ref", activeRefCode);
  if (fromApp) {
    backParams.set("source", "app");
    backParams.set("account", autoAccount);
    if (autoEmail) backParams.set("email", autoEmail);
  }
  backLink.href = `/?${backParams.toString()}`;
}
syncBackLink();

const PLANS = {
  1: { months: 1, title: "Подписка Pro на 1 месяц", totalNum: 299 },
  3: { months: 3, title: "Подписка Pro на 3 месяца", totalNum: 747 },
  6: { months: 6, title: "Подписка Pro на 6 месяцев", totalNum: 1194 },
};

const reqMonths = Number(params.get("months") || "1");
const activePlan = PLANS[reqMonths] || PLANS[1];

let appliedPromoCode = "";
let currentTotalRub = activePlan.totalNum;

function formatRub(n) {
  return `${n.toLocaleString("ru-RU").replace(/\u00a0/g, " ")} ₽`;
}

document.getElementById("order-title").textContent = activePlan.title;
const orderTotalEl = document.getElementById("order-total");
const payBtn = document.getElementById("pay-btn");

function updateTotals(totalNum) {
  currentTotalRub = totalNum;
  const formatted = formatRub(totalNum);
  orderTotalEl.textContent = formatted;
  payBtn.textContent = `Оплатить ${formatted}`;
}
updateTotals(activePlan.totalNum);

const autoBox = document.getElementById("auto-account-box");
const autoNameEl = document.getElementById("auto-account-name");
const manualField = document.getElementById("manual-account-field");
const accountInput = document.getElementById("account");
const receiptEmailInput = document.getElementById("receipt-email");
const promoInput = document.getElementById("promo-code");
const applyPromoBtn = document.getElementById("apply-promo-btn");
const promoNote = document.getElementById("promo-note");
const statusEl = document.getElementById("checkout-status");
let toastTimer = null;
let selfReferralBlocked = false;
const returnOrderUuid = (params.get("order") || "").trim().toLowerCase();

function setCheckoutStatus(kind, msg, autoHideMs = 0) {
  if (toastTimer) {
    clearTimeout(toastTimer);
    toastTimer = null;
  }
  statusEl.className = "checkout-status";
  if (kind && msg) {
    void statusEl.offsetWidth;
    statusEl.className = `checkout-status ${kind}`;
    statusEl.textContent = msg;
    if (autoHideMs > 0) {
      toastTimer = setTimeout(() => {
        statusEl.classList.add("is-hiding");
        setTimeout(() => {
          if (statusEl.classList.contains("is-hiding")) {
            statusEl.className = "checkout-status";
            statusEl.textContent = "";
          }
        }, 280);
      }, autoHideMs);
    }
  } else {
    statusEl.textContent = "";
  }
}

async function verifyReferralEligibility(showInviteToast = false) {
  if (!activeRefCode) {
    selfReferralBlocked = false;
    return true;
  }
  const currentAccount = fromApp ? autoAccount : accountInput.value.trim();
  const currentEmail = receiptEmailInput.value.trim();
  try {
    const q = new URLSearchParams({
      ref: activeRefCode,
      account: currentAccount,
      email: currentEmail,
    });
    const res = await fetch(`/api/referral/resolve?${q.toString()}`);
    const data = await res.json().catch(() => ({}));
    if (data && data.self_referral) {
      if (!hasUrlRef) {
        try { window.localStorage.removeItem("db_ref_code"); } catch {}
        activeRefCode = "";
        selfReferralBlocked = false;
        syncBackLink();
        return true;
      }
      selfReferralBlocked = true;
      payBtn.disabled = true;
      setCheckoutStatus("error", data.message || "Нельзя оплатить подписку по собственной реферальной ссылке.");
      return false;
    }
    const wasBlocked = selfReferralBlocked;
    selfReferralBlocked = false;
    if (!returnOrderUuid) {
      payBtn.disabled = false;
      if (wasBlocked) {
        setCheckoutStatus("", "");
      }
    }
    if (showInviteToast && data && data.valid && data.referrer && !returnOrderUuid) {
      setCheckoutStatus("ref", `Приглашение от ${data.referrer}`, 5000);
    }
    return true;
  } catch {
    return true;
  }
}

if (fromApp) {
  autoBox.hidden = false;
  autoNameEl.textContent = autoAccount;
  manualField.hidden = true;
  accountInput.required = false;
  accountInput.value = autoAccount;
  if (autoEmail) {
    receiptEmailInput.value = autoEmail;
  }
} else {
  autoBox.hidden = true;
  manualField.hidden = false;
  accountInput.required = true;
}

verifyReferralEligibility(!returnOrderUuid);

let refRecheckTimer = null;
function scheduleRefRecheck() {
  if (!activeRefCode) return;
  if (refRecheckTimer) clearTimeout(refRecheckTimer);
  refRecheckTimer = setTimeout(() => {
    verifyReferralEligibility(false);
  }, 260);
}
accountInput.addEventListener("input", scheduleRefRecheck);
accountInput.addEventListener("blur", () => verifyReferralEligibility(false));
receiptEmailInput.addEventListener("blur", () => verifyReferralEligibility(false));

function setPromoNote(kind, msg) {
  promoNote.className = "promo-note" + (kind ? ` ${kind}` : "");
  promoNote.textContent = msg || "";
}

applyPromoBtn.addEventListener("click", async () => {
  const rawCode = promoInput.value.trim().toUpperCase();
  if (!rawCode) {
    appliedPromoCode = "";
    updateTotals(activePlan.totalNum);
    setPromoNote("error", "Введите промокод.");
    promoInput.focus();
    return;
  }
  if (!/^[A-Z0-9_-]{3,24}$/.test(rawCode)) {
    appliedPromoCode = "";
    updateTotals(activePlan.totalNum);
    setPromoNote("error", "Промокод: 3–24 латинских символа, цифры, _ или -.");
    promoInput.focus();
    return;
  }

  applyPromoBtn.disabled = true;
  try {
    const q = new URLSearchParams({
      code: rawCode,
      months: String(activePlan.months),
    });
    const res = await fetch(`/api/promo?${q.toString()}`);
    const data = await res.json().catch(() => ({}));
    if (!res.ok) {
      appliedPromoCode = "";
      updateTotals(activePlan.totalNum);
      setPromoNote("error", data.detail || "Промокод не найден.");
      return;
    }
    appliedPromoCode = data.code || rawCode.toUpperCase();
    updateTotals(data.total_rub);
    setPromoNote("ok", `Промокод ${appliedPromoCode}: скидка ${data.discount_pct}%`);
  } catch {
    setPromoNote("error", "Не удалось проверить промокод.");
  } finally {
    applyPromoBtn.disabled = false;
  }
});

promoInput.addEventListener("input", () => {
  if (appliedPromoCode && promoInput.value.trim().toUpperCase() !== appliedPromoCode) {
    appliedPromoCode = "";
    updateTotals(activePlan.totalNum);
    setPromoNote("", "");
  }
});

document.getElementById("checkout-form").addEventListener("submit", async (e) => {
  e.preventDefault();
  setCheckoutStatus("", "");

  const account = fromApp ? autoAccount : accountInput.value.trim();
  if (account.length < 3 || account.length > 120) {
    setCheckoutStatus("error", "Укажите корректный логин (3–24) или почту аккаунта DotaBooster.");
    accountInput.focus();
    return;
  }

  const receiptEmail = receiptEmailInput.value.trim();
  if (receiptEmail.length < 5 || receiptEmail.length > 120 || !/^[^@\s]+@[^@\s]+\.[^@\s]+$/.test(receiptEmail)) {
    setCheckoutStatus("error", "Укажите корректную почту для чека (до 120 символов).");
    receiptEmailInput.focus();
    return;
  }

  const promoToSend = (appliedPromoCode || promoInput.value.trim()).toUpperCase();
  if (promoToSend && !/^[A-Z0-9_-]{3,24}$/.test(promoToSend)) {
    setCheckoutStatus("error", "Промокод: от 3 до 24 латинских символов, цифр, _ или -.");
    promoInput.focus();
    return;
  }

  const refAllowed = await verifyReferralEligibility(false);
  if (!refAllowed || selfReferralBlocked) {
    return;
  }

  let redirecting = false;
  payBtn.disabled = true;
  payBtn.textContent = "Переход к ЮKassa...";

  try {
    const res = await fetch("/api/checkout", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        account,
        receipt_email: receiptEmail,
        months: activePlan.months,
        promo_code: promoToSend,
        referral_code: activeRefCode,
        source: fromApp ? "app" : "web",
        theme: requestedTheme,
      }),
    });
    const data = await res.json().catch(() => ({}));
    if (!res.ok) {
      setCheckoutStatus("error", data.detail || "Не удалось оформить оплату.");
      return;
    }
    if (data.confirmation_url) {
      redirecting = true;
      window.location.href = data.confirmation_url;
      return;
    }
    setCheckoutStatus("ok", data.message || "Платёж создан.");
    if (typeof window.__triggerSceneSuccessPulse === "function") {
      window.__triggerSceneSuccessPulse();
    }
  } catch {
    setCheckoutStatus("error", "Сервер оплаты недоступен.");
  } finally {
    if (!redirecting && !selfReferralBlocked) {
      payBtn.disabled = false;
      payBtn.textContent = `Оплатить ${formatRub(currentTotalRub)}`;
    }
  }
});

// Verify payment after returning from YooKassa (?order=...)
if (returnOrderUuid && /^[0-9a-f]{32}$/.test(returnOrderUuid)) {
  let attempts = 0;
  async function checkReturnStatus() {
    attempts += 1;
    setCheckoutStatus("pending", "Проверяем статус платежа ЮKassa...");
    payBtn.disabled = true;
    try {
      const res = await fetch(`/api/payments/status?order=${encodeURIComponent(returnOrderUuid)}`);
      const data = await res.json().catch(() => ({}));
      if (!res.ok) {
        setCheckoutStatus("error", data.detail || "Не удалось проверить оплату.");
        payBtn.disabled = false;
        return;
      }
      if (data.status === "succeeded" || data.paid) {
        setCheckoutStatus("ok", data.message || "Оплата подтверждена! Подписка Pro активирована.");
        payBtn.textContent = "Оплачено";
        payBtn.disabled = true;
        if (typeof window.__triggerSceneSuccessPulse === "function") {
          window.__triggerSceneSuccessPulse();
        }
        return;
      }
      if (data.status === "canceled") {
        setCheckoutStatus("error", data.message || "Оплата отменена.");
        payBtn.disabled = false;
        payBtn.textContent = `Оплатить ${formatRub(currentTotalRub)}`;
        return;
      }
      if (attempts < 6) {
        setTimeout(checkReturnStatus, 1400);
      } else {
        setCheckoutStatus("pending", data.message || "Платёж ещё обрабатывается. Если средства списаны, подписка появится автоматически.");
        payBtn.disabled = false;
      }
    } catch {
      setCheckoutStatus("error", "Не удалось проверить статус платежа.");
      payBtn.disabled = false;
    }
  }
  checkReturnStatus();
}
