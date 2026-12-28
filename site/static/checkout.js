const THEMES = ["crimson", "midnight", "emerald", "void", "gold"];
const params = new URLSearchParams(window.location.search);
const requestedTheme = (params.get("theme") || "").toLowerCase();
if (THEMES.includes(requestedTheme)) {
  document.documentElement.setAttribute("data-theme", requestedTheme);
}

const sourceParam = params.get("source") || "";
const autoAccount = (params.get("account") || "").trim();
const autoEmail = (params.get("email") || "").trim();
const fromApp = sourceParam === "app" && autoAccount.length > 0;

const backLink = document.getElementById("back-link");
const backParams = new URLSearchParams({ tab: "pricing" });
if (THEMES.includes(requestedTheme)) backParams.set("theme", requestedTheme);
if (fromApp) {
  backParams.set("source", "app");
  backParams.set("account", autoAccount);
  if (autoEmail) backParams.set("email", autoEmail);
}
backLink.href = `/?${backParams.toString()}`;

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

function setCheckoutStatus(kind, msg) {
  statusEl.className = "checkout-status";
  if (kind && msg) {
    void statusEl.offsetWidth;
    statusEl.className = `checkout-status ${kind}`;
  }
  statusEl.textContent = msg || "";
}

function setPromoNote(kind, msg) {
  promoNote.className = "promo-note" + (kind ? ` ${kind}` : "");
  promoNote.textContent = msg || "";
}

applyPromoBtn.addEventListener("click", async () => {
  const rawCode = promoInput.value.trim();
  if (!rawCode) {
    appliedPromoCode = "";
    updateTotals(activePlan.totalNum);
    setPromoNote("error", "Введите промокод.");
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
  if (!account) {
    setCheckoutStatus("error", "Укажите логин или почту аккаунта DotaBooster.");
    accountInput.focus();
    return;
  }

  const receiptEmail = receiptEmailInput.value.trim();
  if (!/^[^@\s]+@[^@\s]+\.[^@\s]+$/.test(receiptEmail)) {
    setCheckoutStatus("error", "Укажите корректную почту для чека.");
    receiptEmailInput.focus();
    return;
  }

  const promoToSend = appliedPromoCode || promoInput.value.trim();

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
    if (!redirecting) {
      payBtn.disabled = false;
      payBtn.textContent = `Оплатить ${formatRub(currentTotalRub)}`;
    }
  }
});

// Verify payment after returning from YooKassa (?order=...)
const returnOrderUuid = (params.get("order") || "").trim();
if (returnOrderUuid) {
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
