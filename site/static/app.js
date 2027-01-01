const THEMES = ["crimson", "midnight", "burgundy", "emerald", "void", "gold"];
const params = new URLSearchParams(window.location.search);
const requestedTheme = (params.get("theme") || "").toLowerCase();
if (THEMES.includes(requestedTheme)) {
  document.documentElement.setAttribute("data-theme", requestedTheme);
}

const sourceParam = params.get("source") || "";
const accountParam = (params.get("account") || "").trim().slice(0, 120);
const emailParam = (params.get("email") || "").trim().slice(0, 120);
const requestedTab = (params.get("tab") || "").toLowerCase();

const REF_CODE_REGEX = /^[A-Za-z0-9_.-]{3,24}-[0-9a-fA-F]{20}$/;
function normalizeRefCode(raw) {
  const s = (raw || "").trim();
  if (!REF_CODE_REGEX.test(s)) return "";
  const idx = s.lastIndexOf("-");
  return s.slice(0, idx) + "-" + s.slice(idx + 1).toLowerCase();
}
const hasUrlRef = Boolean(normalizeRefCode(params.get("ref")));

function resolveSavedReferral() {
  const urlRef = normalizeRefCode(params.get("ref"));
  if (urlRef) {
    try { window.localStorage.setItem("db_ref_code", urlRef); } catch {}
    return urlRef;
  }
  try {
    return normalizeRefCode(window.localStorage.getItem("db_ref_code"));
  } catch {
    return "";
  }
}
const activeRefCode = resolveSavedReferral();

const siteNav = document.querySelector(".site-nav");
const navGlider = document.getElementById("nav-glider");
const tabButtons = document.querySelectorAll(".nav-tab-btn[data-tab]");
const tabPanels = {
  home: document.getElementById("tab-home"),
  faq: document.getElementById("tab-faq"),
  pricing: document.getElementById("tab-pricing"),
};

function positionGlider(containerEl, gliderEl, activeEl, instant = false) {
  if (!containerEl || !gliderEl || !activeEl) return;
  if (instant) {
    gliderEl.style.transition = "none";
  }
  const padLeft = parseFloat(getComputedStyle(containerEl).paddingLeft) || 0;
  const x = activeEl.offsetLeft - padLeft;
  gliderEl.style.width = `${activeEl.offsetWidth}px`;
  gliderEl.style.transform = `translateX(${x}px)`;
  gliderEl.style.opacity = "1";
  if (instant) {
    gliderEl.getBoundingClientRect();
    gliderEl.style.transition = "";
  }
}

function updateNavGlider(instant = false) {
  if (!siteNav || !navGlider) return;
  positionGlider(siteNav, navGlider, siteNav.querySelector(".nav-tab-btn.active"), instant);
}

function switchTab(tabName, instantGlider = false) {
  const target = tabPanels[tabName] ? tabName : "home";
  tabButtons.forEach((btn) => {
    const active = btn.getAttribute("data-tab") === target;
    btn.classList.toggle("active", active);
    btn.setAttribute("aria-selected", active ? "true" : "false");
  });
  Object.entries(tabPanels).forEach(([name, panel]) => {
    if (!panel) return;
    const isTarget = name === target;
    panel.hidden = !isTarget;
    panel.classList.remove("tab-active");
    if (isTarget) {
      void panel.offsetWidth;
      panel.classList.add("tab-active");
    }
  });
  requestAnimationFrame(() => {
    updateNavGlider(instantGlider);
    if (target === "home") {
      updateMinimapBeam();
      updateVoiceGlider(true);
    } else if (target === "pricing") {
      updatePeriodGlider(true);
    }
    revealActivePanelBlocks(target);
  });
}

const initialTab =
  tabPanels[requestedTab]
    ? requestedTab
    : hasUrlRef || (sourceParam === "app" && accountParam)
      ? "pricing"
      : window.location.hash === "#pricing"
        ? "pricing"
        : window.location.hash === "#faq"
          ? "faq"
          : "home";
switchTab(initialTab, true);

window.addEventListener("resize", () => {
  updateNavGlider(true);
  updateVoiceGlider(true);
  updatePeriodGlider(true);
  updateMinimapBeam();
});
if (document.fonts && document.fonts.ready) {
  document.fonts.ready.then(() => {
    updateNavGlider(true);
    updateVoiceGlider(true);
    updatePeriodGlider(true);
    updateMinimapBeam();
  });
}

tabButtons.forEach((btn) => {
  btn.addEventListener("click", () => {
    switchTab(btn.getAttribute("data-tab"), false);
    window.scrollTo({ top: 0, behavior: "smooth" });
  });
});

// Interactive Minimap Callouts + Pointer Beam
const minimapStage = document.getElementById("minimap-stage");
const minimapCallouts = document.querySelectorAll(".map-callout[data-map-key]");
const minimapPins = document.querySelectorAll(".map-pin[data-pin-key]");
const beamLine = document.getElementById("minimap-beam-line");
const beamDot = document.getElementById("minimap-beam-dot");
let activeMapKey = "missing";

function updateMinimapBeam() {
  if (!minimapStage || !beamLine || !beamDot) return;
  const callout = minimapStage.querySelector(`.map-callout[data-map-key="${activeMapKey}"]`);
  const pin = minimapStage.querySelector(`.map-pin[data-pin-key="${activeMapKey}"]`);
  if (!callout || !pin) return;

  const stRect = minimapStage.getBoundingClientRect();
  if (stRect.width < 10 || stRect.height < 10) return;

  const cRect = callout.getBoundingClientRect();
  const targetPinEl =
    pin.querySelector(".pin-swords-badge, .pin-crosshair-badge, .pin-ward-pair, .pin-hero-img") ||
    pin;
  const pRect = targetPinEl.getBoundingClientRect();
  const isLeft = cRect.left + cRect.width * 0.5 < stRect.left + stRect.width * 0.5;
  const x1 = ((isLeft ? cRect.right : cRect.left) - stRect.left) / stRect.width * 1000;
  const y1 = (cRect.top + cRect.height * 0.5 - stRect.top) / stRect.height * 500;
  const anchorX = activeMapKey === "gank" ? pRect.left + 2 : pRect.left + pRect.width * 0.5;
  const x2 = (anchorX - stRect.left) / stRect.width * 1000;
  const y2 = (pRect.top + pRect.height * 0.5 - stRect.top) / stRect.height * 500;

  beamLine.setAttribute("x1", x1.toFixed(1));
  beamLine.setAttribute("y1", y1.toFixed(1));
  beamLine.setAttribute("x2", x2.toFixed(1));
  beamLine.setAttribute("y2", y2.toFixed(1));
  beamDot.setAttribute("cx", x2.toFixed(1));
  beamDot.setAttribute("cy", y2.toFixed(1));
}

function selectMapFeature(key) {
  activeMapKey = key;
  minimapCallouts.forEach((btn) => {
    btn.classList.toggle("active", btn.getAttribute("data-map-key") === key);
  });
  minimapPins.forEach((pin) => {
    pin.classList.toggle("active", pin.getAttribute("data-pin-key") === key);
  });
  updateMinimapBeam();
}

minimapCallouts.forEach((btn) => {
  const key = btn.getAttribute("data-map-key");
  btn.addEventListener("mouseenter", () => selectMapFeature(key));
  btn.addEventListener("click", () => selectMapFeature(key));
});
requestAnimationFrame(updateMinimapBeam);

// Voice Pack Interactive Player ("Голоса тренера")
const voiceSwitch = document.querySelector(".voice-pack-switch");
const voiceGlider = document.getElementById("voice-glider");
const voicePackBtns = document.querySelectorAll(".voice-pack-btn[data-voice]");
const voicePhraseBtns = document.querySelectorAll(".voice-phrase-btn[data-clip]");
let selectedVoicePack = "anime";
let activeAudio = null;
let playingPhraseBtn = null;

function updateVoiceGlider(instant = false) {
  if (!voiceSwitch || !voiceGlider) return;
  positionGlider(voiceSwitch, voiceGlider, voiceSwitch.querySelector(".voice-pack-btn.active"), instant);
}

function stopPlayingVoice() {
  if (activeAudio) {
    activeAudio.pause();
    activeAudio.currentTime = 0;
    activeAudio = null;
  }
  if (playingPhraseBtn) {
    playingPhraseBtn.classList.remove("playing");
    playingPhraseBtn = null;
  }
}

voicePackBtns.forEach((btn) => {
  btn.addEventListener("click", () => {
    selectedVoicePack = btn.getAttribute("data-voice") || "anime";
    voicePackBtns.forEach((b) => {
      const act = b === btn;
      b.classList.toggle("active", act);
      b.setAttribute("aria-selected", act ? "true" : "false");
    });
    updateVoiceGlider(false);
    stopPlayingVoice();
  });
});
requestAnimationFrame(() => updateVoiceGlider(true));

voicePhraseBtns.forEach((btn) => {
  btn.addEventListener("click", () => {
    const clip = btn.getAttribute("data-clip");
    if (!clip) return;
    const wasSamePlaying = playingPhraseBtn === btn && activeAudio && !activeAudio.paused;
    stopPlayingVoice();
    if (wasSamePlaying) return;

    const audio = new Audio(`/static/audio/${selectedVoicePack}/${clip}`);
    activeAudio = audio;
    playingPhraseBtn = btn;
    btn.classList.add("playing");
    audio.addEventListener("ended", stopPlayingVoice);
    audio.addEventListener("error", stopPlayingVoice);
    audio.play().catch(() => stopPlayingVoice());
  });
});

// Animated Build Stage Card (Screenshot 6 upgrade)
const animatedBuildCard = document.getElementById("animated-build-card");
const buildNodes = document.querySelectorAll(".build-node");
let buildIdx = 0;
let buildHoverPaused = false;

function activateBuildNode(idx) {
  if (!buildNodes.length) return;
  buildIdx = idx % buildNodes.length;
  buildNodes.forEach((node, i) => {
    node.classList.toggle("active", i === buildIdx);
  });
}

if (animatedBuildCard) {
  animatedBuildCard.addEventListener("mouseenter", () => {
    buildHoverPaused = true;
  });
  animatedBuildCard.addEventListener("mouseleave", () => {
    buildHoverPaused = false;
  });
}

buildNodes.forEach((node, idx) => {
  node.addEventListener("mouseenter", () => {
    buildHoverPaused = true;
    activateBuildNode(idx);
  });
  node.addEventListener("click", () => {
    buildHoverPaused = true;
    activateBuildNode(idx);
  });
});

if (buildNodes.length > 1) {
  setInterval(() => {
    if (!buildHoverPaused && !tabPanels.home?.hidden) {
      activateBuildNode(buildIdx + 1);
    }
  }, 2400);
}

// Smooth animated FAQ accordion
document.querySelectorAll(".faq-item").forEach((item) => {
  const trigger = item.querySelector(".faq-trigger");
  if (!trigger) return;
  trigger.addEventListener("click", () => {
    const willOpen = !item.classList.contains("open");
    item.classList.toggle("open", willOpen);
    trigger.setAttribute("aria-expanded", willOpen ? "true" : "false");
  });
});

document.querySelectorAll("[data-switch-tab]").forEach((el) => {
  if (el.classList.contains("nav-tab-btn")) return;
  el.addEventListener("click", (e) => {
    e.preventDefault();
    const targetTab = el.getAttribute("data-switch-tab");
    const scrollTargetId = el.getAttribute("data-scroll-target");
    const openFaqId = el.getAttribute("data-open-faq");
    switchTab(targetTab, false);
    if (openFaqId) {
      const faqEl = document.getElementById(openFaqId);
      if (faqEl) {
        faqEl.classList.add("open");
        const trig = faqEl.querySelector(".faq-trigger");
        if (trig) trig.setAttribute("aria-expanded", "true");
        faqEl.scrollIntoView({ behavior: "smooth", block: "center" });
        return;
      }
    }
    if (scrollTargetId) {
      const targetEl = document.getElementById(scrollTargetId);
      if (targetEl) {
        targetEl.scrollIntoView({ behavior: "smooth", block: "start" });
        return;
      }
    }
    window.scrollTo({ top: 0, behavior: "smooth" });
  });
});

// Pro subscription period switch (smooth glider + animated price swap)
const PRO_PERIODS = {
  1: { months: 1, monthlyText: "299 ₽", btnText: "Выбрать на 1 мес за 299 ₽" },
  3: { months: 3, monthlyText: "249 ₽", btnText: "Выбрать на 3 мес за 747 ₽" },
  6: { months: 6, monthlyText: "199 ₽", btnText: "Выбрать на 6 мес за 1 194 ₽" },
};

let selectedMonths = 1;
const proPriceEl = document.getElementById("pro-price");
const proSubmitBtn = document.getElementById("pro-submit-btn");
const periodSwitch = document.querySelector(".period-switch");
const periodGlider = document.getElementById("period-glider");
const periodButtons = document.querySelectorAll(".period-btn");

function updatePeriodGlider(instant = false) {
  const sw = document.querySelector(".period-switch");
  const gl = document.getElementById("period-glider");
  if (!sw || !gl) return;
  positionGlider(sw, gl, sw.querySelector(".period-btn.active"), instant);
}

function replayPop(el) {
  if (!el) return;
  el.classList.remove("price-pop");
  void el.offsetWidth;
  el.classList.add("price-pop");
}

function setPeriod(months, instant = false) {
  const cfg = PRO_PERIODS[months];
  if (!cfg) return;
  const changed = cfg.months !== selectedMonths;
  selectedMonths = cfg.months;

  periodButtons.forEach((btn) => {
    const active = Number(btn.getAttribute("data-months")) === selectedMonths;
    btn.classList.toggle("active", active);
    btn.setAttribute("aria-selected", active ? "true" : "false");
  });

  updatePeriodGlider(instant);

  if (proPriceEl) {
    proPriceEl.textContent = cfg.monthlyText;
    if (changed && !instant) replayPop(proPriceEl);
  }
  if (proSubmitBtn) {
    proSubmitBtn.textContent = cfg.btnText;
    if (changed && !instant) replayPop(proSubmitBtn);
  }
}

requestAnimationFrame(() => updatePeriodGlider(true));

periodButtons.forEach((btn) => {
  btn.addEventListener("click", () => {
    setPeriod(Number(btn.getAttribute("data-months")), false);
  });
});

const basicBtn = document.querySelector('[data-select-basic="true"]');
if (basicBtn) {
  basicBtn.addEventListener("click", () => {
    if (typeof window.__triggerSceneSuccessPulse === "function") {
      window.__triggerSceneSuccessPulse();
    }
  });
}

let resolvedRefCodeForCheckout = activeRefCode;
let siteSelfRefBlocked = false;

if (proSubmitBtn) {
  proSubmitBtn.addEventListener("click", () => {
    if (siteSelfRefBlocked && hasUrlRef) {
      showSiteToast("error", "Нельзя оплатить подписку по собственной реферальной ссылке.", 5200);
      return;
    }
    const query = new URLSearchParams({ months: String(selectedMonths) });
    if (THEMES.includes(requestedTheme)) {
      query.set("theme", requestedTheme);
    }
    if (resolvedRefCodeForCheckout) {
      query.set("ref", resolvedRefCodeForCheckout);
    }
    if (sourceParam === "app" && accountParam) {
      query.set("source", "app");
      query.set("account", accountParam);
      if (emailParam) {
        query.set("email", emailParam);
      }
    }
    window.location.href = `/checkout?${query.toString()}`;
  });
}

// Documents modal + Screenshot lightbox modal
const DOC_CONTENT = {
  offer: {
    title: "Публичная оферта",
    text: "Настоящая публичная оферта определяет условия предоставления доступа к программному комплексу DotaBooster и дополнительным возможностям подписки Pro. Активация подписки производится для выбранного аккаунта DotaBooster после подтверждения заказа на период 1, 3 или 6 месяцев. Базовый функционал предоставляется бесплатно без ограничения срока.",
  },
  privacy: {
    title: "Персональные данные",
    text: "DotaBooster обрабатывает только минимально необходимые данные для работы учётной записи: логин, электронную почту (для авторизации и отправки чека) и статус активной подписки. Игровые данные считываются локально на устройстве пользователя и не передаются третьим лицам. На сайте аналитика Яндекс Метрики и связанные cookie-файлы подключаются только после вашего согласия в уведомлении о cookie.",
  },
};

const docModal = document.getElementById("doc-modal");
const docTitle = document.getElementById("doc-modal-title");
const docBody = document.getElementById("doc-modal-body");
const shotModal = document.getElementById("shot-modal");
const shotTitle = document.getElementById("shot-modal-title");
const shotImg = document.getElementById("shot-modal-img");

document.querySelectorAll("[data-doc]").forEach((btn) => {
  btn.addEventListener("click", () => {
    const doc = DOC_CONTENT[btn.getAttribute("data-doc")];
    if (!doc || !docModal) return;
    docTitle.textContent = doc.title;
    docBody.textContent = doc.text;
    docModal.hidden = false;
  });
});

document.querySelectorAll("[data-close-modal]").forEach((el) => {
  el.addEventListener("click", () => {
    if (docModal) docModal.hidden = true;
  });
});

document.querySelectorAll("[data-zoom-src]").forEach((btn) => {
  btn.addEventListener("click", () => {
    if (!shotModal || !shotImg || !shotTitle) return;
    shotTitle.textContent = btn.getAttribute("data-zoom-title") || "DotaBooster";
    shotImg.src = btn.getAttribute("data-zoom-src");
    shotImg.alt = shotTitle.textContent;
    shotModal.hidden = false;
  });
});

document.querySelectorAll("[data-close-shot]").forEach((el) => {
  el.addEventListener("click", () => {
    if (shotModal) shotModal.hidden = true;
  });
});

window.addEventListener("keydown", (e) => {
  if (e.key === "Escape") {
    if (docModal && !docModal.hidden) docModal.hidden = true;
    if (shotModal && !shotModal.hidden) shotModal.hidden = true;
  }
});

// Sync header Download button tooltip/link with latest GitHub Release
const dlBtn = document.getElementById("download-app-btn");
if (dlBtn) {
  fetch("/api/latest-release")
    .then((r) => (r.ok ? r.json() : null))
    .then((info) => {
      if (!info || !info.ok) return;
      if (info.download_url) {
        dlBtn.href = info.download_url;
      }
      if (info.version && info.version !== "local") {
        dlBtn.title = `Скачать DotaBooster ${info.version}`;
      }
    })
    .catch(() => {});
}

// Smooth block reveal animations across scroll & tab changes
document.documentElement.classList.add("js-reveal");

const revealSelector = [
  ".hero-block",
  ".hero-3d-stage",
  ".hero-action-wrap",
  ".minimap-showcase-section",
  ".minimap-canvas-frame",
  ".map-callout",
  ".feature-showcase-section .showcase-row",
  ".showcase-copy",
  ".showcase-media",
  ".voice-showcase-section",
  ".voice-phrase-btn",
  ".faq-header",
  ".faq-item",
  ".plans-header",
  ".plan-card",
  ".ref-card",
  ".site-footer",
].join(", ");

const revealElements = Array.from(document.querySelectorAll(revealSelector));

revealElements.forEach((el) => {
  if (el.closest(".map-col-left") && el.classList.contains("map-callout")) {
    el.classList.add("reveal-left");
  } else if (el.closest(".map-col-right") && el.classList.contains("map-callout")) {
    el.classList.add("reveal-right");
  } else if (el.classList.contains("showcase-media") || el.classList.contains("minimap-canvas-frame")) {
    el.classList.add("reveal-media");
  } else if (el.classList.contains("showcase-copy")) {
    const parentRow = el.closest(".showcase-row");
    el.classList.add(parentRow && parentRow.classList.contains("showcase-row-reverse") ? "reveal-right" : "reveal-left");
  }
});

function revealElement(el, delayMs = 0) {
  if (!el || el.classList.contains("is-revealed")) return;
  if (delayMs > 0) {
    el.style.setProperty("--reveal-delay", `${delayMs}ms`);
  }
  el.classList.add("is-revealed");
  el.addEventListener(
    "animationend",
    () => {
      el.classList.add("reveal-settled");
      el.style.removeProperty("--reveal-delay");
      if (el.classList.contains("minimap-showcase-section") || el.classList.contains("map-callout") || el.classList.contains("minimap-canvas-frame")) {
        updateMinimapBeam();
      }
    },
    { once: true }
  );
  setTimeout(() => {
    el.classList.add("reveal-settled");
    el.style.removeProperty("--reveal-delay");
  }, 1100 + delayMs);
}

revealElements.forEach((el) => {
  el.classList.add("reveal-block");
});

const revealObserver =
  typeof IntersectionObserver !== "undefined"
    ? new IntersectionObserver(
        (entries) => {
          let batchIdx = 0;
          entries.forEach((entry) => {
            if (!entry.isIntersecting) return;
            const target = entry.target;
            let delay = Math.min(batchIdx * 75, 300);
            if (target.classList.contains("showcase-copy") || target.classList.contains("showcase-media")) {
              delay = target.classList.contains("showcase-media") ? 170 : 90;
            }
            batchIdx += 1;
            revealElement(target, delay);
            if (target.classList.contains("minimap-showcase-section")) {
              const mapFrame = target.querySelector(".minimap-canvas-frame");
              const callouts = target.querySelectorAll(".map-callout");
              if (mapFrame) revealElement(mapFrame, 90);
              callouts.forEach((c, idx) => revealElement(c, 140 + idx * 90));
            } else if (target.classList.contains("showcase-row")) {
              const copy = target.querySelector(".showcase-copy");
              const media = target.querySelector(".showcase-media");
              if (copy) revealElement(copy, 90);
              if (media) revealElement(media, 190);
            }
            revealObserver.unobserve(target);
          });
        },
        { threshold: 0.14, rootMargin: "0px 0px -10% 0px" }
      )
    : null;

revealElements.forEach((el) => {
  if (revealObserver) {
    revealObserver.observe(el);
  } else {
    revealElement(el, 0);
  }
});

function revealActivePanelBlocks(tabName) {
  const panel = tabPanels[tabName];
  if (!panel) return;
  const targets = panel.querySelectorAll(".reveal-block:not(.is-revealed)");
  let stagger = 0;
  const vh = window.innerHeight || 900;
  targets.forEach((el) => {
    const rect = el.getBoundingClientRect();
    // Only auto-reveal blocks clearly well inside the active viewport (e.g. >18% from bottom edge)
    // so below-fold sections like Minimap & Showcase rows animate freshly when user scrolls to them.
    if (rect.top < vh * 0.84 && rect.bottom > 0) {
      revealElement(el, Math.min(stagger * 75, 280));
      stagger += 1;
      if (revealObserver) revealObserver.unobserve(el);
    }
  });
}

// Keep beam aligned during scroll/reveal
window.addEventListener("scroll", () => {
  if (!tabPanels.home?.hidden) {
    updateMinimapBeam();
  }
}, { passive: true });

const siteToastEl = document.getElementById("site-toast");
let siteToastTimer = null;

function showSiteToast(kind, msg, autoHideMs = 5200) {
  if (!siteToastEl) return;
  if (siteToastTimer) {
    clearTimeout(siteToastTimer);
    siteToastTimer = null;
  }
  siteToastEl.className = "site-toast";
  if (kind && msg) {
    void siteToastEl.offsetWidth;
    siteToastEl.className = `site-toast ${kind}`;
    siteToastEl.textContent = msg;
    if (autoHideMs > 0) {
      siteToastTimer = setTimeout(() => {
        siteToastEl.classList.add("is-hiding");
        setTimeout(() => {
          if (siteToastEl.classList.contains("is-hiding")) {
            siteToastEl.className = "site-toast";
            siteToastEl.textContent = "";
          }
        }, 300);
      }, autoHideMs);
    }
  } else {
    siteToastEl.textContent = "";
  }
}

if (activeRefCode) {
  const refQuery = new URLSearchParams({
    ref: activeRefCode,
    account: accountParam || "",
    email: emailParam || "",
  });
  fetch(`/api/referral/resolve?${refQuery.toString()}`)
    .then((r) => (r.ok ? r.json() : null))
    .then((info) => {
      if (!info || !info.ok) return;
      if (info.self_referral) {
        if (!hasUrlRef) {
          try { window.localStorage.removeItem("db_ref_code"); } catch {}
          resolvedRefCodeForCheckout = "";
          siteSelfRefBlocked = false;
          return;
        }
        siteSelfRefBlocked = true;
        showSiteToast("error", "Нельзя оплатить подписку по собственной реферальной ссылке.", 5800);
        return;
      }
      if (info.valid && info.referrer) {
        showSiteToast("ref", `Приглашение от ${info.referrer}`, 5500);
      }
    })
    .catch(() => {});
}

requestAnimationFrame(() => {
  revealActivePanelBlocks(initialTab);
});
