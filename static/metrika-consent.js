(() => {
  const CONSENT_KEY = "db_cookie_consent";
  const METRIKA_ID = 116173189;
  const METRIKA_SRC = `https://mc.yandex.ru/metrika/tag.js?id=${METRIKA_ID}`;
  let metrikaLoaded = false;

  function readConsent() {
    try {
      return window.localStorage.getItem(CONSENT_KEY) || "";
    } catch {
      return "";
    }
  }

  function saveConsent(val) {
    try {
      window.localStorage.setItem(CONSENT_KEY, val);
    } catch {
      // Ignore storage quota / private mode errors
    }
  }

  function initYandexMetrika() {
    if (metrikaLoaded) return;
    metrikaLoaded = true;

    (function (m, e, t, r, i, k, a) {
      m[i] =
        m[i] ||
        function () {
          (m[i].a = m[i].a || []).push(arguments);
        };
      m[i].l = 1 * new Date();
      for (var j = 0; j < document.scripts.length; j++) {
        if (document.scripts[j].src === r) {
          return;
        }
      }
      k = e.createElement(t);
      a = e.getElementsByTagName(t)[0];
      k.async = 1;
      k.src = r;
      a.parentNode.insertBefore(k, a);
    })(window, document, "script", METRIKA_SRC, "ym");

    window.ym(METRIKA_ID, "init", {
      ssr: true,
      webvisor: true,
      clickmap: true,
      ecommerce: "dataLayer",
      referrer: document.referrer,
      url: location.href,
      accurateTrackBounce: true,
      trackLinks: true,
    });
  }

  function showCookieBanner() {
    if (document.getElementById("cookie-banner") || !document.body) return;

    const banner = document.createElement("aside");
    banner.id = "cookie-banner";
    banner.className = "cookie-banner";
    banner.setAttribute("role", "dialog");
    banner.setAttribute("aria-live", "polite");
    banner.setAttribute("aria-label", "Уведомление об использовании cookie");

    const topLine = document.createElement("div");
    topLine.className = "plan-top-line";
    banner.appendChild(topLine);

    const text = document.createElement("p");
    text.className = "cookie-banner-text";
    text.append("Мы используем файлы cookie для работы сайта и аналитики. ");

    const docBtn = document.createElement("a");
    docBtn.href = "/#privacy";
    docBtn.className = "cookie-banner-link";
    docBtn.textContent = "Подробнее";
    docBtn.addEventListener("click", (e) => {
      const privacyTrigger = document.querySelector('[data-doc="privacy"]');
      if (privacyTrigger) {
        e.preventDefault();
        privacyTrigger.click();
      }
    });
    text.appendChild(docBtn);
    banner.appendChild(text);

    const actions = document.createElement("div");
    actions.className = "cookie-banner-actions";

    const declineBtn = document.createElement("button");
    declineBtn.type = "button";
    declineBtn.id = "cookie-decline-btn";
    declineBtn.className = "cookie-btn cookie-btn-muted";
    declineBtn.textContent = "Отклонить";

    const acceptBtn = document.createElement("button");
    acceptBtn.type = "button";
    acceptBtn.id = "cookie-accept-btn";
    acceptBtn.className = "cookie-btn cookie-btn-accept";
    acceptBtn.textContent = "Принять";

    function dismiss(decision) {
      saveConsent(decision);
      banner.classList.add("cookie-banner-hiding");
      setTimeout(() => banner.remove(), 240);
      if (decision === "accepted") {
        initYandexMetrika();
      }
    }

    acceptBtn.addEventListener("click", () => dismiss("accepted"));
    declineBtn.addEventListener("click", () => dismiss("declined"));

    actions.appendChild(declineBtn);
    actions.appendChild(acceptBtn);
    banner.appendChild(actions);

    document.body.appendChild(banner);
  }

  function bootstrap() {
    const consent = readConsent();
    if (consent === "accepted") {
      initYandexMetrika();
    } else if (!consent) {
      // Render cookie notice strictly before initializing Metrika or setting cookies
      showCookieBanner();
    }
  }

  if (document.body) {
    bootstrap();
  } else {
    document.addEventListener("DOMContentLoaded", bootstrap, { once: true });
  }

  window.__dbCookieConsent = {
    get: readConsent,
    isMetrikaActive: () => metrikaLoaded,
  };
})();
