(() => {
  const loginView = document.getElementById("admin-login-view");
  const dashView = document.getElementById("admin-dashboard-view");
  const adminNav = document.getElementById("admin-nav");
  const adminGlider = document.getElementById("admin-nav-glider");
  const logoutBtn = document.getElementById("admin-logout-btn");
  const toastEl = document.getElementById("admin-toast");

  const loginForm = document.getElementById("admin-login-form");
  const loginErr = document.getElementById("admin-login-error");
  const searchInput = document.getElementById("admin-search");

  const createModal = document.getElementById("create-user-modal");
  const createForm = document.getElementById("create-user-form");
  const createErr = document.getElementById("create-user-error");

  let activeTab = "users";
  let currentAdminUsername = "";
  let toastTimer = null;

  function showToast(msg, isError = false) {
    if (!toastEl) return;
    toastEl.textContent = msg;
    toastEl.className = "admin-toast " + (isError ? "error" : "ok");
    toastEl.hidden = false;
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => {
      toastEl.hidden = true;
    }, 3500);
  }

  function formatDate(ts) {
    if (!ts) return "—";
    try {
      return new Date(ts * 1000).toLocaleString("ru-RU", {
        day: "2-digit",
        month: "2-digit",
        year: "numeric",
        hour: "2-digit",
        minute: "2-digit",
      });
    } catch {
      return "—";
    }
  }

  function moveGlider(btn) {
    if (!adminGlider || !btn) return;
    adminGlider.style.width = `${btn.offsetWidth}px`;
    adminGlider.style.transform = `translateX(${btn.offsetLeft - 4}px)`;
    adminGlider.style.opacity = "1";
  }

  function setTab(tab) {
    activeTab = tab;
    document.querySelectorAll("[data-admin-tab]").forEach((btn) => {
      const on = btn.dataset.adminTab === tab;
      btn.classList.toggle("active", on);
      btn.setAttribute("aria-selected", on ? "true" : "false");
      if (on) moveGlider(btn);
    });
    document.getElementById("admin-panel-users").hidden = tab !== "users";
    document.getElementById("admin-panel-subs").hidden = tab !== "subs";
    document.getElementById("admin-panel-promos").hidden = tab !== "promos";
    document.getElementById("admin-panel-alerts").hidden = tab !== "alerts";
  }

  async function apiFetch(url, opts = {}) {
    const res = await fetch(url, {
      credentials: "same-origin",
      headers: {
        "Content-Type": "application/json",
        ...(opts.headers || {}),
      },
      ...opts,
    });
    let data = {};
    try {
      data = await res.json();
    } catch {}
    if (!res.ok) {
      const err = new Error(data.detail || `Ошибка ${res.status}`);
      err.status = res.status;
      throw err;
    }
    return data;
  }

  function makePill(text, cls = "") {
    const span = document.createElement("span");
    span.className = `admin-pill ${cls}`.trim();
    span.textContent = text;
    return span;
  }

  function makeBtn(label, cls, onClick) {
    const b = document.createElement("button");
    b.type = "button";
    b.className = `admin-btn admin-btn-sm ${cls}`.trim();
    b.textContent = label;
    b.addEventListener("click", onClick);
    return b;
  }

  function renderUsers(users) {
    const tbody = document.getElementById("admin-users-tbody");
    tbody.replaceChildren();
    if (!users.length) {
      const tr = document.createElement("tr");
      const td = document.createElement("td");
      td.colSpan = 6;
      td.style.textAlign = "center";
      td.style.color = "var(--muted)";
      td.textContent = "Пользователи не найдены";
      tr.appendChild(td);
      tbody.appendChild(tr);
      return;
    }

    users.forEach((u) => {
      const tr = document.createElement("tr");

      const tdId = document.createElement("td");
      tdId.textContent = String(u.id);
      tr.appendChild(tdId);

      const tdUser = document.createElement("td");
      const nameWrap = document.createElement("div");
      nameWrap.style.display = "flex";
      nameWrap.style.alignItems = "center";
      nameWrap.style.gap = "8px";
      const strong = document.createElement("strong");
      strong.textContent = u.username;
      nameWrap.appendChild(strong);
      if (u.referral_code) {
        const refPill = makePill(
          u.referrals_count ? `${u.referral_code} · ${u.referrals_count} пригл.` : u.referral_code,
          u.referrals_count ? "ok" : ""
        );
        refPill.title = u.referred_by ? `Приглашён: ${u.referred_by}` : "Реферальный код пользователя";
        nameWrap.appendChild(refPill);
      }
      tdUser.appendChild(nameWrap);
      tr.appendChild(tdUser);

      const tdEmail = document.createElement("td");
      tdEmail.style.color = "var(--muted)";
      tdEmail.textContent = u.email || "—";
      tr.appendChild(tdEmail);

      const tdSub = document.createElement("td");
      if (u.subscription?.active) {
        tdSub.appendChild(makePill(`Pro · ${u.subscription.days_left} дн.`, "pro"));
      } else {
        tdSub.appendChild(makePill("Базовая", ""));
      }
      tr.appendChild(tdSub);

      const tdCreated = document.createElement("td");
      tdCreated.style.color = "var(--muted)";
      tdCreated.textContent = formatDate(u.created_at);
      tr.appendChild(tdCreated);

      const tdAct = document.createElement("td");
      const box = document.createElement("div");
      box.className = "admin-actions";
      box.appendChild(
        makeBtn("+1 мес Pro", "admin-btn-primary", () => grantPro(u.username, 1))
      );
      box.appendChild(makeBtn("+3 мес", "", () => grantPro(u.username, 3)));
      if (u.subscription?.active) {
        box.appendChild(
          makeBtn("Снять Pro", "admin-btn-danger", () => revokePro(u.username))
        );
      }
      if (u.username.toLowerCase() !== currentAdminUsername.toLowerCase()) {
        box.appendChild(
          makeBtn(u.is_admin ? "Убрать Admin" : "Сделать Admin", "", () =>
            toggleRole(u.username, !u.is_admin)
          )
        );
        box.appendChild(
          makeBtn("Удалить", "admin-btn-danger", () => deleteUser(u.username))
        );
      }
      tdAct.appendChild(box);
      tr.appendChild(tdAct);
      tbody.appendChild(tr);
    });
  }

  function renderSubs(subs) {
    const tbody = document.getElementById("admin-subs-tbody");
    tbody.replaceChildren();
    if (!subs.length) {
      const tr = document.createElement("tr");
      const td = document.createElement("td");
      td.colSpan = 9;
      td.style.textAlign = "center";
      td.style.color = "var(--muted)";
      td.textContent = "Записей о подписках пока нет";
      tr.appendChild(td);
      tbody.appendChild(tr);
      return;
    }

    subs.forEach((s) => {
      const tr = document.createElement("tr");
      const durLabel = s.days > 0 && !s.months ? `${s.days} дн.` : `${s.months} мес`;
      const cells = [
        String(s.id),
        s.username,
        durLabel,
        `${s.amount_rub} ₽`,
        s.method === "admin" ? "Админ" : s.method === "referral" ? "Реферал" : "Сайт",
        s.promo_code || "—",
        s.note || s.receipt_email || "—",
      ];
      cells.forEach((val, idx) => {
        const td = document.createElement("td");
        td.textContent = val;
        if (idx === 5 || idx === 6) td.style.color = "var(--muted)";
        tr.appendChild(td);
      });

      const tdStatus = document.createElement("td");
      if (s.status === "active") {
        tdStatus.appendChild(makePill("Активна", "ok"));
      } else if (s.status === "revoked") {
        tdStatus.appendChild(makePill("Отозвана", "revoked"));
      } else {
        tdStatus.appendChild(makePill("Истекла", ""));
      }
      tr.appendChild(tdStatus);

      const tdDate = document.createElement("td");
      tdDate.style.color = "var(--muted)";
      tdDate.textContent = formatDate(s.created_at);
      tr.appendChild(tdDate);
      tbody.appendChild(tr);
    });
  }

  function renderPromos(promos) {
    const tbody = document.getElementById("admin-promos-tbody");
    tbody.replaceChildren();
    if (!promos.length) {
      const tr = document.createElement("tr");
      const td = document.createElement("td");
      td.colSpan = 4;
      td.style.textAlign = "center";
      td.style.color = "var(--muted)";
      td.textContent = "Промокодов нет";
      tr.appendChild(td);
      tbody.appendChild(tr);
      return;
    }
    promos.forEach((p) => {
      const tr = document.createElement("tr");
      const tdCode = document.createElement("td");
      const strong = document.createElement("strong");
      strong.textContent = p.code;
      tdCode.appendChild(strong);
      tr.appendChild(tdCode);

      const tdPct = document.createElement("td");
      tdPct.textContent = `−${p.discount_pct}%`;
      tr.appendChild(tdPct);

      const tdSt = document.createElement("td");
      tdSt.appendChild(makePill(p.active ? "Активен" : "Отключён", p.active ? "ok" : ""));
      tr.appendChild(tdSt);

      const tdAct = document.createElement("td");
      const box = document.createElement("div");
      box.className = "admin-actions";
      box.appendChild(
        makeBtn(p.active ? "Отключить" : "Включить", "", () => togglePromo(p.code))
      );
      box.appendChild(
        makeBtn("Удалить", "admin-btn-danger", () => deletePromo(p.code))
      );
      tdAct.appendChild(box);
      tr.appendChild(tdAct);
      tbody.appendChild(tr);
    });
  }

  function renderAlerts(alerts, openCount) {
    const badge = document.getElementById("admin-alerts-badge");
    if (badge) {
      badge.hidden = !openCount;
      badge.textContent = String(openCount || 0);
    }
    const tbody = document.getElementById("admin-alerts-tbody");
    if (!tbody) return;
    tbody.replaceChildren();
    if (!alerts || !alerts.length) {
      const tr = document.createElement("tr");
      const td = document.createElement("td");
      td.colSpan = 8;
      td.style.textAlign = "center";
      td.style.color = "var(--muted)";
      td.textContent = "Алертов пока нет";
      tr.appendChild(td);
      tbody.appendChild(tr);
      return;
    }

    alerts.forEach((a) => {
      const tr = document.createElement("tr");

      const tdId = document.createElement("td");
      tdId.textContent = String(a.id);
      tr.appendChild(tdId);

      const tdUser = document.createElement("td");
      const uTitle = document.createElement("strong");
      uTitle.textContent = a.username || "Гость";
      tdUser.appendChild(uTitle);
      if (a.contact) {
        const sub = document.createElement("div");
        sub.style.fontSize = "11.5px";
        sub.style.color = "var(--muted)";
        sub.textContent = a.contact;
        tdUser.appendChild(sub);
      }
      if (a.app_version) {
        const ver = document.createElement("div");
        ver.style.fontSize = "11px";
        ver.style.color = "var(--subtle)";
        ver.textContent = `v${a.app_version}`;
        tdUser.appendChild(ver);
      }
      tr.appendChild(tdUser);

      const tdCat = document.createElement("td");
      tdCat.appendChild(makePill(a.category || "Другое", ""));
      tr.appendChild(tdCat);

      const tdBody = document.createElement("td");
      const tStrong = document.createElement("strong");
      tStrong.textContent = a.title;
      tdBody.appendChild(tStrong);
      const desc = document.createElement("div");
      desc.className = "admin-alert-desc";
      desc.textContent = a.description;
      tdBody.appendChild(desc);
      tr.appendChild(tdBody);

      const tdShots = document.createElement("td");
      if (Array.isArray(a.screenshots) && a.screenshots.length) {
        const wrap = document.createElement("div");
        wrap.className = "admin-alert-thumbs";
        a.screenshots.forEach((src, sIdx) => {
          const btn = document.createElement("button");
          btn.type = "button";
          btn.className = "admin-alert-thumb";
          btn.title = `Открыть скриншот ${sIdx + 1}`;
          const img = document.createElement("img");
          img.src = src;
          img.alt = `Скриншот ${sIdx + 1}`;
          btn.appendChild(img);
          btn.addEventListener("click", () => {
            const modal = document.getElementById("admin-shot-modal");
            const modalImg = document.getElementById("admin-shot-img");
            const modalTitle = document.getElementById("admin-shot-title");
            if (modal && modalImg && modalTitle) {
              modalTitle.textContent = `${a.title} — скриншот ${sIdx + 1}`;
              modalImg.src = src;
              modal.hidden = false;
            }
          });
          wrap.appendChild(btn);
        });
        tdShots.appendChild(wrap);
      } else {
        tdShots.style.color = "var(--muted)";
        tdShots.textContent = "—";
      }
      tr.appendChild(tdShots);

      const tdSt = document.createElement("td");
      const st = String(a.status || "new");
      if (st === "resolved") {
        tdSt.appendChild(makePill("Решён", "ok"));
      } else if (st === "in_progress") {
        tdSt.appendChild(makePill("В работе", "pro"));
      } else {
        tdSt.appendChild(makePill("Новый", "warn"));
      }
      tr.appendChild(tdSt);

      const tdDate = document.createElement("td");
      tdDate.style.color = "var(--muted)";
      tdDate.textContent = formatDate(a.created_at);
      tr.appendChild(tdDate);

      const tdAct = document.createElement("td");
      const box = document.createElement("div");
      box.className = "admin-actions";
      if (st !== "in_progress") {
        box.appendChild(
          makeBtn("В работе", "", () => setAlertStatus(a.id, "in_progress"))
        );
      }
      if (st !== "resolved") {
        box.appendChild(
          makeBtn("Решено", "admin-btn-primary", () => setAlertStatus(a.id, "resolved"))
        );
      } else {
        box.appendChild(
          makeBtn("Открыть", "", () => setAlertStatus(a.id, "new"))
        );
      }
      box.appendChild(
        makeBtn("Удалить", "admin-btn-danger", () => deleteAlert(a.id))
      );
      tdAct.appendChild(box);
      tr.appendChild(tdAct);

      tbody.appendChild(tr);
    });
  }

  async function setAlertStatus(alertId, status) {
    try {
      await apiFetch(`/api/admin/alerts/${alertId}/status`, {
        method: "POST",
        body: JSON.stringify({ status }),
      });
      const msgMap = {
        new: `Алерт #${alertId} открыт снова`,
        in_progress: `Алерт #${alertId} взят в работу`,
        resolved: `Алерт #${alertId} отмечен решённым`,
      };
      showToast(msgMap[status] || `Статус алерта #${alertId} обновлён`);
      await loadOverview();
    } catch (err) {
      showToast(err.message, true);
    }
  }

  async function deleteAlert(alertId) {
    try {
      await apiFetch(`/api/admin/alerts/${alertId}`, {
        method: "DELETE",
      });
      showToast(`Алерт #${alertId} удалён`);
      await loadOverview();
    } catch (err) {
      showToast(err.message, true);
    }
  }

  async function loadOverview() {
    const q = searchInput ? searchInput.value.trim() : "";
    try {
      const data = await apiFetch(`/api/admin/overview?q=${encodeURIComponent(q)}`);
      document.getElementById("kpi-users").textContent = String(data.stats.total_users);
      document.getElementById("kpi-pro").textContent = String(data.stats.pro_users);
      document.getElementById("kpi-subs").textContent = String(data.stats.total_subscriptions);
      document.getElementById("kpi-revenue").textContent = `${data.stats.total_revenue_rub} ₽`;
      renderUsers(data.users);
      renderSubs(data.subscriptions);
      renderPromos(data.promos);
      renderAlerts(data.alerts || [], data.stats.open_alerts || 0);
      const activeBtn = document.querySelector("[data-admin-tab].active");
      if (activeBtn && !adminNav.hidden) moveGlider(activeBtn);
    } catch (err) {
      if (err.status === 401) {
        showLogin();
      } else {
        showToast(err.message, true);
      }
    }
  }

  async function grantPro(username, months) {
    try {
      await apiFetch(`/api/admin/users/${encodeURIComponent(username)}/grant`, {
        method: "POST",
        body: JSON.stringify({ months }),
      });
      showToast(`Подписка Pro (${months} мес.) выдана пользователю ${username}`);
      await loadOverview();
    } catch (err) {
      showToast(err.message, true);
    }
  }

  async function revokePro(username) {
    try {
      await apiFetch(`/api/admin/users/${encodeURIComponent(username)}/revoke`, {
        method: "POST",
        body: "{}",
      });
      showToast(`Подписка пользователя ${username} переведена на Базовую`);
      await loadOverview();
    } catch (err) {
      showToast(err.message, true);
    }
  }

  async function toggleRole(username, isAdmin) {
    try {
      await apiFetch(`/api/admin/users/${encodeURIComponent(username)}/role`, {
        method: "POST",
        body: JSON.stringify({ is_admin: isAdmin }),
      });
      showToast(`Права пользователя ${username} обновлены`);
      await loadOverview();
    } catch (err) {
      showToast(err.message, true);
    }
  }

  async function deleteUser(username) {
    try {
      await apiFetch(`/api/admin/users/${encodeURIComponent(username)}`, {
        method: "DELETE",
      });
      showToast(`Пользователь ${username} удалён из SQLite`);
      await loadOverview();
    } catch (err) {
      showToast(err.message, true);
    }
  }

  async function togglePromo(code) {
    try {
      await apiFetch(`/api/admin/promos/${encodeURIComponent(code)}/toggle`, {
        method: "POST",
        body: "{}",
      });
      showToast(`Статус промокода ${code} обновлён`);
      await loadOverview();
    } catch (err) {
      showToast(err.message, true);
    }
  }

  async function deletePromo(code) {
    try {
      await apiFetch(`/api/admin/promos/${encodeURIComponent(code)}`, {
        method: "DELETE",
      });
      showToast(`Промокод ${code} удалён`);
      await loadOverview();
    } catch (err) {
      showToast(err.message, true);
    }
  }

  function showLogin() {
    loginView.hidden = false;
    dashView.hidden = true;
    adminNav.hidden = true;
    logoutBtn.hidden = true;
  }

  async function showDashboard(username) {
    currentAdminUsername = username;
    loginView.hidden = true;
    dashView.hidden = false;
    adminNav.hidden = false;
    logoutBtn.hidden = false;
    requestAnimationFrame(() => setTab(activeTab));
    await loadOverview();
  }

  loginForm.addEventListener("submit", async (e) => {
    e.preventDefault();
    loginErr.textContent = "";
    loginErr.className = "checkout-status";
    const username = document.getElementById("admin-username").value.trim();
    const password = document.getElementById("admin-password").value;
    if (username.length < 3 || username.length > 120) {
      loginErr.textContent = "Укажите логин администратора (3–120 символов).";
      loginErr.className = "checkout-status error";
      return;
    }
    if (password.length < 6 || password.length > 64) {
      loginErr.textContent = "Пароль должен быть от 6 до 64 символов.";
      loginErr.className = "checkout-status error";
      return;
    }
    try {
      const data = await apiFetch("/api/admin/login", {
        method: "POST",
        body: JSON.stringify({ username, password }),
      });
      await showDashboard(data.username);
    } catch (err) {
      loginErr.textContent = err.message;
      loginErr.className = "checkout-status error";
    }
  });

  logoutBtn.addEventListener("click", async () => {
    await apiFetch("/api/admin/logout", { method: "POST", body: "{}" }).catch(() => {});
    showLogin();
  });

  document.querySelectorAll("[data-admin-tab]").forEach((btn) => {
    btn.addEventListener("click", () => setTab(btn.dataset.adminTab));
  });

  document.getElementById("admin-refresh-btn").addEventListener("click", loadOverview);
  document.getElementById("admin-refresh-subs-btn").addEventListener("click", loadOverview);
  document.getElementById("admin-refresh-alerts-btn")?.addEventListener("click", loadOverview);
  document.querySelectorAll("[data-close-admin-shot]").forEach((el) => {
    el.addEventListener("click", () => {
      const m = document.getElementById("admin-shot-modal");
      if (m) m.hidden = true;
    });
  });

  let searchDebounce = null;
  searchInput.addEventListener("input", () => {
    clearTimeout(searchDebounce);
    searchDebounce = setTimeout(loadOverview, 180);
  });

  document.getElementById("open-create-user-btn").addEventListener("click", () => {
    createErr.textContent = "";
    createErr.className = "checkout-status";
    createForm.reset();
    createModal.hidden = false;
  });

  document.querySelectorAll("[data-close-create-user]").forEach((el) => {
    el.addEventListener("click", () => {
      createModal.hidden = true;
    });
  });

  createForm.addEventListener("submit", async (e) => {
    e.preventDefault();
    createErr.textContent = "";
    createErr.className = "checkout-status";
    const username = document.getElementById("new-user-login").value.trim();
    const email = document.getElementById("new-user-email").value.trim();
    const password = document.getElementById("new-user-password").value;
    const proMonths = Number(document.getElementById("new-user-pro").value || 0);
    const isAdmin = document.getElementById("new-user-admin").checked;
    if (!/^[A-Za-z0-9_.-]{3,24}$/.test(username)) {
      createErr.textContent = "Логин: 3–24 символа (латиница, цифры, _, ., -).";
      createErr.className = "checkout-status error";
      return;
    }
    if (email.length < 5 || email.length > 120 || !/^[^@\s]+@[^@\s]+\.[^@\s]+$/.test(email)) {
      createErr.textContent = "Укажите корректную почту (до 120 символов).";
      createErr.className = "checkout-status error";
      return;
    }
    if (password.length < 6 || password.length > 64) {
      createErr.textContent = "Пароль должен содержать от 6 до 64 символов.";
      createErr.className = "checkout-status error";
      return;
    }
    try {
      await apiFetch("/api/admin/users", {
        method: "POST",
        body: JSON.stringify({
          username,
          email,
          password,
          pro_months: proMonths,
          is_admin: isAdmin,
        }),
      });
      createModal.hidden = true;
      showToast(`Пользователь ${username} добавлен в SQLite`);
      await loadOverview();
    } catch (err) {
      createErr.textContent = err.message;
      createErr.className = "checkout-status error";
    }
  });

  document.getElementById("admin-promo-form").addEventListener("submit", async (e) => {
    e.preventDefault();
    const code = document.getElementById("promo-code-input").value.trim().toUpperCase();
    const pct = Number(document.getElementById("promo-pct-input").value || 0);
    if (!/^[A-Z0-9_-]{3,24}$/.test(code)) {
      showToast("Код промокода: 3–24 латинских символа, цифры, _ или -.", true);
      return;
    }
    if (!Number.isInteger(pct) || pct < 1 || pct > 90) {
      showToast("Скидка должна быть целым числом от 1% до 90%.", true);
      return;
    }
    try {
      await apiFetch("/api/admin/promos", {
        method: "POST",
        body: JSON.stringify({ code, discount_pct: pct }),
      });
      document.getElementById("promo-code-input").value = "";
      document.getElementById("promo-pct-input").value = "";
      showToast(`Промокод ${code.toUpperCase()} (−${pct}%) сохранён`);
      await loadOverview();
    } catch (err) {
      showToast(err.message, true);
    }
  });

  window.addEventListener("resize", () => {
    const active = document.querySelector("[data-admin-tab].active");
    if (active && !adminNav.hidden) moveGlider(active);
  });

  apiFetch("/api/admin/me")
    .then((me) => showDashboard(me.username))
    .catch(() => showLogin());
})();
