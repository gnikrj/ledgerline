// Ledgerline console: core. State, engine calls, routing, shell, drawers, toasts, palette.
// Views live in views/*.js and register themselves on LL.views.
(function () {
  "use strict";
  const A = window.LLActions;
  const DATA = window.LEDGERLINE_DATA;
  const LL = (window.LL = { A, DATA, views: {}, act: {}, forms: {}, ui: {}, filters: {}, M: null, run: null });
  const KEY = "ledgerline-console-v1", PREFS = "ledgerline-console-prefs";
  const $ = (s, r) => (r || document).querySelector(s);
  const $$ = (s, r) => Array.from((r || document).querySelectorAll(s));
  const esc = (s) => String(s == null ? "" : s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
  LL.esc = esc; LL.$ = $; LL.$$ = $$;

  // ---- state ---------------------------------------------------------------------------------
  // The demo company is stored dated early 2026. Slide it forward whole months so it reads as
  // recent, and pin "today" to the visitor's actual date. The slide is the largest one that keeps
  // every seeded event on or before today (early in a month that means last month is waiting to close).
  const d0 = new Date();
  const nowISO = `${d0.getFullYear()}-${String(d0.getMonth() + 1).padStart(2, "0")}-${String(d0.getDate()).padStart(2, "0")}`;
  const lastSeed = DATA.company.events.map((e) => e.date).sort().pop() || DATA.company.as_of;
  let SHIFT = Math.max(0, A.monthsBetween(A.monthOf(lastSeed), A.monthOf(nowISO)));
  if (SHIFT > 0 && A.shiftDate(lastSeed, SHIFT) > nowISO) SHIFT -= 1;
  const base = A.shiftScenario(DATA.company, SHIFT);
  const TODAY = nowISO > base.as_of || SHIFT > 0 ? nowISO : base.as_of;
  base.as_of = TODAY;
  LL.company = base; LL.shift = SHIFT;
  const fresh = () => ({ today: TODAY, user: [], seq: 0, shift: SHIFT });
  let state = fresh();
  LL.state = state;
  function load() {
    try {
      const s = JSON.parse(localStorage.getItem(KEY) || "null");
      // keep the visitor's own actions; never let the saved clock sit behind the real date
      if (s && typeof s.today === "string" && Array.isArray(s.user) && (s.shift || 0) === SHIFT) state = { today: s.today > TODAY ? s.today : TODAY, user: s.user, seq: s.seq || 0, shift: SHIFT };
    } catch (e) { /* ignore a bad saved state */ }
    LL.state = state;
  }
  function save() { try { localStorage.setItem(KEY, JSON.stringify(state)); } catch (e) { /* private mode */ } }

  let prefs = { theme: "light", density: "comfortable", v: 2 }; // paper is the brand look; Dark and System stay in Preferences
  try {
    const saved = JSON.parse(localStorage.getItem(PREFS) || "{}");
    if (saved.v !== 2) delete saved.theme; // visitors from the midnight era start on paper
    prefs = Object.assign(prefs, saved, { v: 2 });
  } catch (e) { /* ignore */ }
  function applyPrefs() {
    const d = document.documentElement;
    const sys = matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
    d.setAttribute("data-theme", prefs.theme === "system" ? sys : prefs.theme);
    d.setAttribute("data-density", prefs.density);
    try { localStorage.setItem(PREFS, JSON.stringify(prefs)); } catch (e) { /* ignore */ }
  }
  LL.prefs = () => prefs;

  // ---- engine ---------------------------------------------------------------------------------
  LL.scenario = () => A.buildScenario(base, state.user, state.today);
  function recompute() {
    const sc = LL.scenario();
    const out = LL.run(sc, state.today);
    if (!out.ok) { LL.lastError = out.error; return false; }
    LL.M = A.model(out, sc, state.today);
    return true;
  }
  LL.plainError = (msg) => `The engine could not use that input (${msg}). Nothing was changed. Check the values and try again, or use Undo last action.`;

  // commit: apply a change, re-run the engine, say what changed, and say what the controls caught.
  LL.commit = function (opts) {
    const snap = JSON.stringify(state);
    const before = LL.M;
    for (const e of opts.events || []) state.user.push({ ev: e.ev, label: e.label || A.describeEvent(e.ev, before), id: ++state.seq });
    if (opts.today) state.today = opts.today;
    document.documentElement.classList.add("is-busy");
    setTimeout(() => {
      const ok = recompute();
      document.documentElement.classList.remove("is-busy");
      if (!ok) {
        state = JSON.parse(snap); LL.state = state; recompute();
        LL.toast(LL.plainError(LL.lastError), { kind: "bad" });
        if (opts.done) opts.done(false);
        render();
        return;
      }
      save();
      const after = LL.M;
      render();
      const msg = opts.msg ? opts.msg(before, after) : null;
      if (msg) LL.toast(msg, { action: opts.toastAction });
      for (const r of A.newExceptions(before.T.exceptions, after.T.exceptions)) {
        const t = A.exceptionToast(r);
        LL.toast(t.text, { kind: t.kind, sticky: t.kind === "caught" });
      }
      if (opts.done) opts.done(true);
    }, 30);
  };

  LL.undo = function () {
    if (!state.user.length) { LL.toast("Nothing to undo yet. Undo only removes actions you added.", {}); return; }
    const last = state.user[state.user.length - 1];
    state.user.pop(); save();
    LL.commit({ msg: () => `Undid: ${last.label}` });
  };
  LL.reset = function () {
    state = fresh(); LL.state = state; save();
    LL.commit({ msg: () => "Demo reset to Northbeam Data on " + A.longDate(base.as_of) + "." });
  };
  LL.setToday = function (date, why) {
    LL.commit({ today: date, msg: () => `Today is now ${A.longDate(date)}.${why ? " " + why : ""}` });
  };
  LL.advance = (days) => LL.setToday(A.addDays(state.today, days));
  LL.toMonthEnd = function () {
    const end = A.monthEnd(A.monthOf(state.today));
    LL.setToday(end === state.today ? A.monthEnd(A.nextMonth(A.monthOf(state.today))) : end);
  };

  // ---- toasts ---------------------------------------------------------------------------------
  LL.toast = function (text, opts) {
    opts = opts || {};
    const box = $("#toasts");
    const el = document.createElement("div");
    el.className = "toast" + (opts.kind === "caught" ? " toast--caught" : "");
    el.innerHTML = `<div class="toast__text">${esc(text)}</div>` + (opts.action ? `<button type="button" data-toast-action>${esc(opts.action.label)}</button>` : "") + `<button type="button" aria-label="Dismiss message" data-toast-close>Dismiss</button>`;
    const kill = () => { el.classList.add("is-leaving"); setTimeout(() => el.remove(), 260); };
    el.querySelector("[data-toast-close]").onclick = kill;
    if (opts.action) el.querySelector("[data-toast-action]").onclick = () => { opts.action.run(); kill(); };
    box.appendChild(el);
    while (box.children.length > 5) box.firstChild.remove();
    setTimeout(kill, opts.sticky ? 14000 : opts.action ? 12000 : 7000);
  };

  // ---- small html helpers ------------------------------------------------------------------------------
  LL.ui.badge = (text, kind) => `<span class="badge${kind ? " badge--" + kind : ""}">${esc(text)}</span>`;
  LL.ui.money = (c) => `<td class="num">${A.money(c)}</td>`;
  LL.ui.empty = (title, body) => `<div class="empty"><strong>${esc(title)}</strong>${esc(body || "")}</div>`;
  LL.ui.link = (href, text, cls) => `<a class="${cls || "row-link"}" href="${esc(href)}">${esc(text)}</a>`;
  // cols: [{label, num, html(row)}]
  LL.ui.table = function (cols, rows, opts) {
    opts = opts || {};
    if (!rows.length) return LL.ui.empty(opts.emptyTitle || "Nothing here", opts.emptyBody || "");
    const head = cols.map((c) => `<th scope="col"${c.num ? ' class="num"' : ""}>${esc(c.label)}</th>`).join("");
    const body = rows.map((r) => `<tr${opts.rowClass && opts.rowClass(r) ? ` class="${opts.rowClass(r)}"` : ""}>${cols.map((c) => `<td class="${c.num ? "num" : ""}${c.cls ? " " + c.cls : ""}">${c.html(r)}</td>`).join("")}</tr>`).join("");
    return `<div class="table-wrap"><table class="table"><thead><tr>${head}</tr></thead><tbody>${body}</tbody></table></div>`;
  };
  LL.ui.field = function (o) {
    const id = "f-" + o.name;
    return `<div class="field"><label class="field__label" for="${id}">${esc(o.label)}${o.optional ? " (optional)" : ""}</label>${o.html}${o.hint ? `<span class="field__hint" id="${id}-hint">${o.hint}</span>` : ""}<div class="field__error" id="${id}-err" data-error-for="${o.name}" role="alert"></div></div>`;
  };
  LL.ui.input = (name, o) => { o = o || {}; return `<input class="input" id="f-${name}" name="${name}" type="${o.type || "text"}" value="${esc(o.value || "")}" ${o.placeholder ? `placeholder="${esc(o.placeholder)}"` : ""} ${o.inputmode ? `inputmode="${o.inputmode}"` : ""} autocomplete="off" ${o.list ? `list="${o.list}"` : ""}>`; };
  LL.ui.select = (name, opts, value) => `<select class="select" id="f-${name}" name="${name}">${opts.map((o) => `<option value="${esc(o.v)}"${o.v === value ? " selected" : ""}>${esc(o.l)}</option>`).join("")}</select>`;
  LL.ui.showErrors = function (form, errs) {
    $$("[data-error-for]", form).forEach((el) => { const m = errs[el.dataset.errorFor]; el.textContent = m || ""; const inp = $(`[name="${el.dataset.errorFor}"]`, form); if (inp) { if (m) inp.setAttribute("aria-invalid", "true"); else inp.removeAttribute("aria-invalid"); } });
    const first = Object.keys(errs)[0];
    if (first) { const inp = $(`[name="${first}"]`, form); if (inp) inp.focus(); }
    return Object.keys(errs).length === 0;
  };
  LL.ui.val = (form, name) => { const el = form.elements[name]; return el ? el.value.trim() : ""; };
  LL.ui.required = (form, errs, name, msg) => { if (!LL.ui.val(form, name)) errs[name] = msg; };

  // ---- drawer (focus trap, Esc to close) -------------------------------------------------------------------
  let drawer = null;
  LL.ui.openDrawer = function (d) {
    LL.ui.closeDrawer(true);
    const opener = document.activeElement;
    const scrim = document.createElement("div"); scrim.className = "scrim";
    const el = document.createElement("aside"); el.className = "drawer"; el.setAttribute("role", "dialog"); el.setAttribute("aria-modal", "true"); el.setAttribute("aria-labelledby", "drawer-title");
    $("#overlays").append(scrim, el);
    drawer = { d, el, scrim, opener };
    paintDrawer(true);
    requestAnimationFrame(() => { scrim.classList.add("is-open"); el.classList.add("is-open"); });
    scrim.onclick = () => LL.ui.closeDrawer();
    el.addEventListener("keydown", trap);
  };
  function paintDrawer(focus) {
    if (!drawer) return;
    const { d, el } = drawer;
    const crumbs = (d.crumbs || []).map((c) => (c[1] ? `<a href="${esc(c[1])}" data-close-drawer>${esc(c[0])}</a>` : esc(c[0]))).join(" / ");
    el.innerHTML = `<div class="drawer__head"><div><div class="crumbs">${crumbs}</div><h2 class="drawer__title" id="drawer-title" tabindex="-1">${esc(d.title)}</h2></div><button type="button" class="btn btn--secondary btn--icon" aria-label="Close panel" data-act="closeDrawer">Close</button></div><div class="drawer__body">${d.render()}</div>`;
    if (d.bind) d.bind($(".drawer__body", el));
    if (focus) { const f = $("input, select, textarea", el) || $("#drawer-title", el); f.focus(); }
  }
  LL.ui.refreshDrawer = () => { if (drawer && drawer.d.refresh) { const keep = document.activeElement && document.activeElement.id; paintDrawer(false); if (keep) { const e = document.getElementById(keep); if (e) e.focus(); } } };
  LL.ui.closeDrawer = function (quick) {
    if (!drawer) return;
    const { el, scrim, opener } = drawer; drawer = null;
    el.classList.remove("is-open"); scrim.classList.remove("is-open");
    const gone = () => { el.remove(); scrim.remove(); };
    if (quick) gone(); else setTimeout(gone, 240);
    if (opener && opener.focus && document.contains(opener)) opener.focus();
  };
  function trap(e) {
    if (e.key !== "Tab" || !drawer) return;
    const f = $$("a[href], button:not([disabled]), input, select, textarea, [tabindex]:not([tabindex='-1'])", drawer.el).filter((x) => x.offsetParent !== null);
    if (!f.length) return;
    const first = f[0], last = f[f.length - 1];
    if (e.shiftKey && document.activeElement === first) { e.preventDefault(); last.focus(); }
    else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first.focus(); }
  }

  // ---- routing ----------------------------------------------------------------------------------------------------
  // Seven groups. The first page in a group is where the group opens; the rest show once you are in it.
  const GROUPS = [
    ["Overview", [["overview", "Overview"]]],
    ["Customers", [["customers", "Customers"], ["contracts", "Contracts"]]],
    ["Usage", [["metering", "Metering"], ["billing/run", "Bill run"], ["billing", "Usage billing"], ["billing/launch", "Launch readiness"]]],
    ["Receivables", [["invoices", "Invoices and aging"], ["cash", "Cash application"], ["collections", "Collections"]]],
    ["Revenue", [["revenue", "Revenue"], ["close", "Month-end close"]]],
    ["Analytics", [["analytics", "Cash cycle"], ["analytics/usage", "Usage trends"]]],
    ["Controls", [["controls", "Controls"], ["events", "Event log"]]],
  ];
  const NAV = GROUPS.flatMap(([, pages]) => pages);
  LL.NAV = NAV;
  // the red eyebrow over each page title: what the page is for, in a few words
  const EYEBROW = {
    overview: "Order to cash, today", customers: "Who owes what", contracts: "What was sold", invoices: "Billed and owed",
    metering: "Product to invoice", billing: "Consumption billing", notifications: "For the billing team", cash: "Cash in", collections: "Getting paid",
    revenue: "ASC 606, posted daily", analytics: "Cash cycle", close: "Month end", controls: "SOX controls",
    events: "Every input, in order", portal: "Customer view", about: "About this demo", feedback: "Ideas welcome",
  };
  LL.route = () => { const h = location.hash.replace(/^#\/?/, "") || "overview"; const [path, qs] = h.split("?"); const parts = path.split("/").map(decodeURIComponent); const q = {}; (qs || "").split("&").filter(Boolean).forEach((kv) => { const [k, v] = kv.split("="); q[k] = decodeURIComponent(v || ""); }); return { name: parts[0], a: parts[1], b: parts[2], q, hash: h }; };
  LL.go = (h) => { if (location.hash === "#/" + h) render(); else location.hash = "#/" + h; };

  function renderTopbar() {
    const t = state.today;
    $("#topbar").innerHTML = `
      <a class="topbar__mark" href="../" aria-label="Ledgerline home"><svg class="stair" viewBox="0 0 64 64" aria-hidden="true"><rect class="s1" x="0" y="40" width="20" height="24"/><rect class="s2" x="20" y="20" width="20" height="44"/><rect class="s3" x="40" y="0" width="24" height="64"/></svg><span>Ledgerline</span></a>
      <span class="topbar__sep" aria-hidden="true">/</span>
      <a class="topbar__brand" href="#/overview" aria-label="Northbeam Data, Inc. Go to Overview">Northbeam Data, Inc. <small>demo, synthetic</small></a>
      <div class="topbar__today"><span>Today</span><strong>${esc(A.longDate(t))}</strong></div>
      <div class="topbar__acts"><div class="topbar__group" role="group" aria-label="Move today forward">
        <button class="btn btn--quiet btn--small" type="button" data-act="advance" data-days="1" title="Shortcut: ]">+1 day</button>
        <button class="btn btn--quiet btn--small" type="button" data-act="advance" data-days="7">+1 week</button>
        <button class="btn btn--quiet btn--small" type="button" data-act="monthEnd">Go to month end</button>
      </div>
      <span class="topbar__status" aria-live="polite"></span>
      <span class="topbar__spacer"></span>
      <div class="topbar__group">
        ${(() => { const n = LL.notifications && LL.M ? LL.notifications(LL.M).filter((x) => x.kind !== "info").length : 0; return `<a class="btn btn--quiet btn--small" href="#/notifications" title="Notifications (shortcut: g n)" aria-label="Alerts${n ? ", " + n + " need attention" : ""}">Alerts${n ? ` <span class="nav__count">${n}</span>` : ""}</a>`; })()}
        <button class="btn btn--secondary btn--small" type="button" data-act="undo" ${state.user.length ? "" : "disabled"} title="Undo last action (shortcut: u)" aria-label="Undo last action">Undo</button>
        <span class="topbar__group" id="reset-slot"><button class="btn btn--secondary btn--small" type="button" data-act="reset">Reset demo</button></span>
        <button class="btn btn--quiet btn--small" type="button" data-act="palette" aria-label="Search and run commands" title="Ctrl+K">Search <span class="kbd">Ctrl K</span></button>
        <button class="btn btn--secondary btn--small" type="button" data-act="prefs" aria-haspopup="dialog" aria-expanded="false">Preferences</button>
      </div></div>`;
  }
  function renderSidebar(route) {
    const M = LL.M;
    const counts = {
      metering: (M.T.meter_exceptions || []).filter((r) => r.status === "open" && !A.launchHold(r)).length,
      "billing/run": A.drafts(M).length,
      cash: M.unappliedPayments.length + M.aiPending.length,
      collections: M.pastDue.filter((r) => Number(r.days_past_due) > 30).length,
      close: M.months.filter((m) => m.pastEnd).length,
    };
    const at = NAV.some(([k]) => k === `${route.name}/${route.a}`) ? `${route.name}/${route.a}` : ({ portal: "customers", notifications: "overview" })[route.name] || route.name;
    const count = (n) => (n ? `<span class="nav__count" aria-label="${n} need attention">${n}</span>` : "");
    const pageLink = ([k, label]) => `<a class="nav__item nav__item--sub" href="#/${k}"${k === at ? ' aria-current="page"' : ""}><span>${esc(label)}</span>${count(counts[k])}</a>`;
    const open = GROUPS.find(([, pages]) => pages.some(([k]) => k === at));
    $("#sidebar").innerHTML = `<nav class="nav" aria-label="Main">${GROUPS.map((g) => {
      const [label, pages] = g, on = g === open;
      if (pages.length === 1) return pageLink(pages[0]).replace(" nav__item--sub", "");
      return `<a class="nav__item${on ? " is-open" : ""}" href="#/${pages[0][0]}"><span>${esc(label)}</span>${on ? "" : count(A.sum(pages, ([k]) => counts[k] || 0))}</a>${on ? `<div class="nav__sub">${pages.map(pageLink).join("")}</div>` : ""}`;
    }).join("")}</nav>${open && open[1].length > 1 ? `<nav class="nav nav--phone" aria-label="${esc(open[0])} pages">${open[1].map(pageLink).join("")}</nav>` : ""}
      <div class="sidebar__foot"><a href="#/feedback">Send feedback</a><br><a href="#/about">About this demo</a><br><a href="#" data-act="shortcuts">Keyboard shortcuts (?)</a></div>`;
  }

  const folds = new Set();
  const foldKey = (d) => LL.route().name + "|" + (d.querySelector("summary") || d).textContent;
  document.addEventListener("toggle", (e) => { if (e.target.isConnected && e.target.matches("#main details")) folds[e.target.open ? "add" : "delete"](foldKey(e.target)); }, true);

  function render() {
    renderTopbar();
    const route = LL.route();
    let v = LL.views[route.name];
    if (!v) { v = LL.views.overview; }
    const key = v === LL.views[route.name] ? route.name : "overview";
    renderSidebar({ name: key, a: route.a });
    const focused = document.activeElement && document.activeElement.id;
    const caret = document.activeElement && document.activeElement.selectionStart;
    const info = v.page(LL.M, route);
    if (key !== "feedback") LL._fromPage = info.title;
    document.title = `${info.title} | Ledgerline console`;
    const crumbs = (info.crumbs || []).map((c) => (c[1] ? `<a href="${esc(c[1])}">${esc(c[0])}</a>` : `<span>${esc(c[0])}</span>`)).join(" / ");
    $("#main").innerHTML = `<div class="view ${info.work ? "view--work" : "view--story"}">
      <div class="page__head"><div class="page__row"><div>${crumbs ? `<div class="crumbs">${crumbs}</div>` : EYEBROW[key] ? `<div class="eyebrow">${esc(info.eyebrow || EYEBROW[key])}</div>` : ""}<h1 class="page__title">${esc(info.title)}</h1>${info.sub ? `<p class="page__sub">${info.sub}</p>` : ""}</div>${info.actions ? `<div class="btn-row">${info.actions}</div>` : ""}</div></div>
      ${info.body}</div>`;
    // keep the fold-outs a person opened open, when an action or the slider redraws the page
    document.querySelectorAll("#main details").forEach((d) => { if (folds.has(foldKey(d))) d.open = true; });
    if (info.bind) info.bind($("#main"), LL.M, route);
    if (focused) { const e = document.getElementById(focused); if (e && e.tagName) { e.focus(); if (caret != null && e.setSelectionRange) try { e.setSelectionRange(caret, caret); } catch (x) { /* not a text input */ } } }
    LL.ui.refreshDrawer();
  }
  LL.render = render;

  // Keep "today" on the real date while the page stays open (e.g. past midnight, or a tab left
  // open for days). Only moves forward, never behind a date the visitor advanced to themselves.
  const localISO = () => { const d = new Date(); return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`; };
  function rollToRealDate() {
    const now = localISO();
    if (now > state.today && A.monthsBetween(A.monthOf(TODAY), A.monthOf(now)) === 0) LL.commit({ today: now });
    else if (A.monthOf(now) !== A.monthOf(TODAY) && now > state.today) location.reload(); // new month: re-slide the calendar
  }
  setInterval(rollToRealDate, 60 * 1000);
  document.addEventListener("visibilitychange", () => { if (!document.hidden) rollToRealDate(); });
  window.addEventListener("hashchange", () => { const r = LL.route(); render(); if (!LL._noScroll) { window.scrollTo(0, 0); } $("#main").focus({ preventScroll: true }); void r; });

  // ---- events: delegated clicks, form submits, inputs -----------------------------------------------------------------------
  document.addEventListener("click", (e) => {
    const cd = e.target.closest("[data-close-drawer]"); if (cd) LL.ui.closeDrawer(true);
    const el = e.target.closest("[data-act]");
    if (!el) return;
    const fn = LL.act[el.dataset.act];
    if (fn) { e.preventDefault(); fn(el, e); }
  });
  document.addEventListener("submit", (e) => {
    const f = e.target.closest("form[data-form]");
    if (!f) return;
    e.preventDefault();
    const fn = LL.forms[f.dataset.form];
    if (fn) fn(f, e);
  });
  document.addEventListener("input", (e) => {
    const el = e.target.closest("[data-filter]");
    if (el) { LL.filters[el.dataset.filter] = el.value; render(); }
    const ch = e.target.closest("[data-change]");
    if (ch && LL.act[ch.dataset.change]) LL.act[ch.dataset.change](ch, e);
  });
  document.addEventListener("change", (e) => { const ch = e.target.closest("[data-onchange]"); if (ch && LL.act[ch.dataset.onchange]) LL.act[ch.dataset.onchange](ch, e); });

  LL.act.closeDrawer = () => LL.ui.closeDrawer();
  LL.act.advance = (el) => LL.advance(Number(el.dataset.days));
  LL.act.monthEnd = () => LL.toMonthEnd();
  LL.act.undo = () => LL.undo();
  // inline confirmation: the Reset button turns into "Reset everything? Yes, reset / Cancel" for 6 seconds
  let resetTimer = null;
  const resetIdle = () => { clearTimeout(resetTimer); const s = $("#reset-slot"); if (s) s.innerHTML = '<span class="topbar__group" id="reset-slot"><button class="btn btn--secondary btn--small" type="button" data-act="reset">Reset demo</button></span>'; };
  LL.act.reset = () => {
    const s = $("#reset-slot"); if (!s) return;
    s.innerHTML = '<span class="topbar__confirm">Reset everything?</span><button class="btn btn--primary btn--small" type="button" data-act="resetYes">Yes, reset</button><button class="btn btn--secondary btn--small" type="button" data-act="resetNo">Cancel</button>';
    const y = s.querySelector("[data-act=resetYes]"); if (y) y.focus();
    clearTimeout(resetTimer); resetTimer = setTimeout(resetIdle, 6000);
  };
  LL.act.resetYes = () => { clearTimeout(resetTimer); LL.reset(); };
  LL.act.resetNo = resetIdle;
  LL.act.shortcuts = () => LL.ui.shortcutSheet();
  LL.act.palette = () => LL.ui.palette();
  LL.act.prefs = (el) => togglePrefs(el);

  // ---- preferences popover -----------------------------------------------------------------------------------------------
  function togglePrefs(btn) {
    const ex = $("#prefs"); if (ex) { ex.remove(); btn.setAttribute("aria-expanded", "false"); btn.focus(); return; }
    const p = document.createElement("div"); p.className = "popover"; p.id = "prefs"; p.setAttribute("role", "dialog"); p.setAttribute("aria-label", "Preferences");
    const seg = (name, items, cur) => `<div class="btn-row" role="group" aria-label="${name}">${items.map(([v, l]) => `<button type="button" class="chip" data-act="pref" data-k="${name}" data-v="${v}" aria-pressed="${cur === v}">${l}</button>`).join("")}</div>`;
    p.innerHTML = `<div class="field"><span class="field__label">Theme</span>${seg("theme", [["system", "System"], ["light", "Light"], ["dark", "Dark"]], prefs.theme)}</div>
      <div class="field"><span class="field__label">Density</span>${seg("density", [["comfortable", "Comfortable"], ["compact", "Compact"]], prefs.density)}<span class="field__hint">Work screens are always compact. This also tightens Overview, Revenue and Close.</span></div>
      <button type="button" class="btn btn--secondary btn--small" data-act="prefs">Done</button>`;
    document.body.appendChild(p); btn.setAttribute("aria-expanded", "true");
    const f = $(".chip[aria-pressed='true']", p); if (f) f.focus();
    p.addEventListener("keydown", (e) => { if (e.key === "Escape") { e.stopPropagation(); togglePrefs($("[data-act='prefs']")); } });
  }
  LL.act.pref = (el) => { prefs[el.dataset.k] = el.dataset.v; applyPrefs(); $$("[data-act='pref'][data-k='" + el.dataset.k + "']").forEach((b) => b.setAttribute("aria-pressed", String(b.dataset.v === el.dataset.v))); };

  // ---- shortcut sheet and command palette ------------------------------------------------------------------------------------------
  LL.ui.shortcutSheet = function () {
    LL.ui.openDrawer({ crumbs: [["Help"]], title: "Keyboard shortcuts", render: () => `<div class="shortcuts">
      <span><span class="kbd">g</span> then <span class="kbd">o</span></span><span>Overview</span>
      <span><span class="kbd">g</span> then <span class="kbd">c</span></span><span>Customers</span>
      <span><span class="kbd">g</span> then <span class="kbd">t</span></span><span>Contracts</span>
      <span><span class="kbd">g</span> then <span class="kbd">i</span></span><span>Invoices and aging</span>
      <span><span class="kbd">g</span> then <span class="kbd">a</span></span><span>Cash application</span>
      <span><span class="kbd">g</span> then <span class="kbd">l</span></span><span>Collections</span>
      <span><span class="kbd">g</span> then <span class="kbd">r</span></span><span>Revenue</span>
      <span><span class="kbd">g</span> then <span class="kbd">y</span></span><span>Analytics</span>
      <span><span class="kbd">g</span> then <span class="kbd">m</span></span><span>Close</span>
      <span><span class="kbd">g</span> then <span class="kbd">u</span></span><span>Metering</span>
      <span><span class="kbd">g</span> then <span class="kbd">d</span></span><span>Bill run</span>
      <span><span class="kbd">g</span> then <span class="kbd">k</span></span><span>Controls</span>
      <span><span class="kbd">g</span> then <span class="kbd">e</span></span><span>Event log</span>
      <span><span class="kbd">n</span></span><span>Record a payment</span>
      <span><span class="kbd">]</span></span><span>Move today forward one day</span>
      <span><span class="kbd">u</span></span><span>Undo last action</span>
      <span><span class="kbd">Ctrl</span> + <span class="kbd">K</span></span><span>Search and run commands</span>
      <span><span class="kbd">?</span></span><span>This sheet</span>
      <span><span class="kbd">Esc</span></span><span>Close a panel</span></div>` });
  };

  LL.ui.palette = function () {
    if ($("#palette")) return;
    const M = LL.M, items = [];
    const go = (label, hash, hint) => items.push({ label, hint: hint || "Go to", run: () => LL.go(hash) });
    NAV.concat([["notifications", "Notifications"]]).forEach(([k, l]) => go(l, k, "Screen"));
    const nm = M.nextToClose;
    items.push({ label: "Record payment", hint: "Action", run: () => LL.go("cash/record") });
    if (nm) items.push({ label: "Close " + A.monthName(nm.month), hint: nm.status === "ready" ? "Action" : "Not yet: month is still open", run: () => LL.go("close") });
    items.push({ label: "Advance 1 day", hint: "Action", run: () => LL.advance(1) }, { label: "Advance 1 week", hint: "Action", run: () => LL.advance(7) }, { label: "Advance to month end", hint: "Action", run: () => LL.toMonthEnd() },
      { label: "Undo last action", hint: "Action", run: () => LL.undo() }, { label: "Reset demo", hint: "Action", run: () => LL.toast("Reset everything? This clears what you added and returns today to " + A.longDate(base.as_of) + ".", { action: { label: "Yes, reset", run: () => LL.reset() } }) }, { label: "Keyboard shortcuts", hint: "Help", run: () => LL.ui.shortcutSheet() });
    M.customers.forEach((c) => go(c.name, "customers/" + c.id, "Customer"));
    M.scenario.contracts.forEach((k) => go(`${k.id} ${M.custName(k.customer)}`, "contracts/" + k.id, "Contract"));
    M.T.invoices.forEach((i) => items.push({ label: i.invoice + "  " + M.custName(i.customer), hint: "Invoice", run: () => { LL.go("invoices"); setTimeout(() => LL.act.openInvoice({ dataset: { id: i.invoice } }), 60); } }));
    const wrap = document.createElement("div");
    wrap.id = "palette-wrap";
    wrap.innerHTML = `<div class="scrim is-open" data-pal-close></div><div class="palette" id="palette" role="dialog" aria-modal="true" aria-label="Command palette"><input class="palette__input" id="pal-in" placeholder="Jump to a screen, customer, contract or invoice, or run an action" aria-label="Search" autocomplete="off" role="combobox" aria-expanded="true" aria-controls="pal-list"><ul class="palette__list" id="pal-list" role="listbox"></ul></div>`;
    wrap.firstChild.style.zIndex = 65;
    document.body.appendChild(wrap);
    const opener = document.activeElement;
    const input = $("#pal-in"), list = $("#pal-list");
    let sel = 0, shown = [];
    const paint = () => {
      const q = input.value.trim().toLowerCase();
      shown = items.filter((i) => !q || (i.label + " " + i.hint).toLowerCase().includes(q)).slice(0, 40);
      sel = Math.min(sel, Math.max(0, shown.length - 1));
      list.innerHTML = shown.length ? shown.map((i, n) => `<li class="palette__item" role="option" id="pal-${n}" data-n="${n}" aria-selected="${n === sel}"><span>${esc(i.label)}</span><small>${esc(i.hint)}</small></li>`).join("") : `<li class="empty"><strong>No match</strong>Try a customer name, an invoice number, or "close".</li>`;
      const s = $("[aria-selected='true']", list); if (s) { input.setAttribute("aria-activedescendant", s.id); s.scrollIntoView({ block: "nearest" }); }
    };
    const close = () => { wrap.remove(); if (opener && opener.focus) opener.focus(); };
    const choose = (n) => { const it = shown[n]; close(); if (it) it.run(); };
    input.oninput = () => { sel = 0; paint(); };
    input.onkeydown = (e) => {
      if (e.key === "ArrowDown") { e.preventDefault(); sel = Math.min(sel + 1, shown.length - 1); paint(); }
      else if (e.key === "ArrowUp") { e.preventDefault(); sel = Math.max(sel - 1, 0); paint(); }
      else if (e.key === "Enter") { e.preventDefault(); choose(sel); }
      else if (e.key === "Escape") { e.stopPropagation(); close(); }
    };
    list.onclick = (e) => { const li = e.target.closest("[data-n]"); if (li) choose(Number(li.dataset.n)); };
    $("[data-pal-close]", wrap).onclick = close;
    paint(); input.focus();
  };

  // ---- keyboard shortcuts ---------------------------------------------------------------------------------------------------------------
  let gPending = false, gTimer = null;
  document.addEventListener("keydown", (e) => {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") { e.preventDefault(); LL.ui.palette(); return; }
    if (e.key === "Escape") { const p = $("#prefs"); if (!p) LL.ui.closeDrawer(); return; }
    const tag = (e.target.tagName || "").toLowerCase();
    if (["input", "select", "textarea"].includes(tag) || e.ctrlKey || e.metaKey || e.altKey || $("#palette")) return;
    if (gPending) {
      gPending = false; clearTimeout(gTimer);
      const map = { o: "overview", c: "customers", t: "contracts", i: "invoices", a: "cash", l: "collections", r: "revenue", y: "analytics", m: "close", k: "controls", e: "events", n: "notifications", b: "billing", d: "billing/run", u: "metering", s: "analytics/usage" };
      if (map[e.key]) { e.preventDefault(); LL.go(map[e.key]); }
      return;
    }
    if (e.key === "g") { gPending = true; gTimer = setTimeout(() => (gPending = false), 1200); return; }
    if (e.key === "n") { e.preventDefault(); LL.go("cash/record"); }
    else if (e.key === "]") { e.preventDefault(); LL.advance(1); }
    else if (e.key === "u") { e.preventDefault(); LL.undo(); }
    else if (e.key === "?") { e.preventDefault(); LL.ui.shortcutSheet(); }
  });

  // ---- boot (called by boot.js once the views are registered) --------------------------------------------------------------------------------------
  LL.boot = async function () {
    load(); applyPrefs();
    $("#main").innerHTML = `<div class="empty"><strong>Loading the engine</strong>The Ledgerline engine runs in your browser as WebAssembly.</div>`;
    try {
      const resp = await fetch("../playground/ledgerline.wasm?v=" + (document.querySelector("script[src*=\"app.js?v=\"]") || { src: "v=0" }).src.split("v=").pop());
      if (!resp.ok) throw new Error("HTTP " + resp.status);
      const { instance } = await WebAssembly.instantiate(await resp.arrayBuffer(), {});
      LL.run = A.runner(instance.exports, DATA.policy);
    } catch (err) {
      $("#main").innerHTML = `<div class="empty"><strong>The engine did not load</strong>${esc(err.message)}. If you opened this file directly, serve the docs folder over http instead (for example, python -m http.server in docs), then open /app/.</div>`;
      return;
    }
    if (!recompute()) { state = fresh(); LL.state = state; save(); recompute(); }
    if (!location.hash) history.replaceState(null, "", "#/overview");
    render();
  };
})();
