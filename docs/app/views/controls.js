// Controls, Event log, About.
(function () {
  "use strict";
  const LL = window.LL, A = LL.A, esc = LL.esc, U = LL.ui;
  const GH = "https://github.com/gnikrj/ledgerline";

  // how a visitor can make each control fire from this console
  const HOW = {
    "C-04": "Record usage on a contract, then send the same event again.",
    "C-05": "Record a payment with a payment ID that is already used.",
    "C-07": "Record usage dated in a month that is already closed.",
    "C-09": "Approve a write-off as the person who posted it.",
    "C-17": "Review an AI match as the person who changed the AI policy.",
    "C-37": "Add bursts of usage for a card customer on Usage billing.",
  };
  const NEVER = "Can't be broken here: code that tries to won't compile.";
  const TIE = "A tie-out. It would light only if the books stopped agreeing.";
  for (const id of ["C-02", "C-03"]) HOW[id] = NEVER;
  for (const id of ["C-06", "C-08", "C-10", "C-11", "C-12"]) HOW[id] = TIE;

  function scorecard(M) {
    const lit = M.controls.filter((c) => Number(c.exceptions) > 0).length;
    const tiles = M.controls.map((c) => {
      const on = Number(c.exceptions) > 0;
      const fresh = on && LL._lit && !LL._lit.has(c.control_id);
      return `<div class="score-tile${on ? " is-lit" : ""}${fresh ? " is-new" : ""}"><span class="score-tile__id">${esc(c.control_id)}</span>
        <span class="score-tile__name">${esc(A.CONTROL_NAMES[c.control_id] || "")}</span>
        <span class="score-tile__how">${on ? `Caught ${esc(c.exceptions)}` : esc(HOW[c.control_id] || "Fires on its own when the data calls for it.")}</span></div>`;
    }).join("");
    LL._lit = new Set(M.controls.filter((c) => Number(c.exceptions) > 0).map((c) => c.control_id));
    return `<section class="section"><div class="section__head"><h2 class="section__title">${lit} of ${M.controls.length} controls have caught something</h2><span class="section__note">Try to light the rest. Each one is a mistake the engine stops.</span></div>
      <div class="score-grid">${tiles}</div></section>`;
  }

  LL.views.controls = {
    page(M) {
      const held = M.summary.controls_total - M.summary.controls_failed;
      const pol = LL.DATA.policy;
      const body = scorecard(M) + `
        <div class="statusline" style="margin-bottom:var(--space-4)">${held === M.summary.controls_total ? U.badge(`${held} of ${M.summary.controls_total} held`, "good") : U.badge(`${M.summary.controls_failed} failed`, "bad")} <span>${M.caught.length ? `${M.caught.length} potential defect${M.caught.length === 1 ? "" : "s"} caught. ` : ""}Trial balance ${M.tbTies ? "ties" : "does not tie"}.</span></div>
        <div class="surface surface--flush">${U.table([
          { label: "ID", html: (c) => esc(c.control_id) },
          { label: "Control", cls: "wrap", html: (c) => `${esc(A.CONTROL_NAMES[c.control_id] || "")}${A.COMPILER_ENFORCED.includes(c.control_id) ? " " + U.badge("Also enforced by the compiler") : ""}` },
          { label: "Items tested", num: true, html: (c) => c.population },
          { label: "Potential defects caught", num: true, html: (c) => (Number(c.exceptions) > 0 ? `<b class="is-attention">${c.exceptions}</b>` : "0") },
          { label: "Result", html: (c) => (c.result === "Pass" ? U.badge("Held", "good") : U.badge("Failed", "bad")) },
          { label: "What the engine says", cls: "wrap", html: (c) => `<span class="muted">${esc(c.note)}</span>` },
        ], M.controls)}</div>
        <p class="section__note" style="margin-top:var(--space-3)">A control that catches a potential defect counts as held. It fails only if a defect got through. Six controls (C-01, C-02, C-03, C-05, C-46, C-48) are also enforced by the compiler: the code that breaks them does not compile. See the <a href="${GH}/tree/main/tests/compile_fail" target="_blank" rel="noopener">compile-fail tests</a>.</p>
        <section class="section"><div class="section__head"><h2 class="section__title">Exceptions log</h2><span class="section__note">Potential defects caught, flags, and notes from the engine</span></div><div class="surface surface--flush">${U.table([
          { label: "Date", cls: "nowrap", html: (e) => A.longDate(e.date) },
          { label: "Kind", html: (e) => (e.kind === "control exception caught" ? U.badge("Caught", "attention") : U.badge(e.kind === "flag" ? "Flag" : "Note")) },
          { label: "Control", html: (e) => esc(e.control) }, { label: "Reference", html: (e) => esc(e.reference) }, { label: "Detail", cls: "wrap", html: (e) => esc(e.detail) },
        ], M.exceptions, { emptyTitle: "Nothing caught yet", emptyBody: "Try a duplicate payment ID, usage sent twice, or a write-off approved by the same person." })}</div></section>
        <section class="section"><div class="section__head"><h2 class="section__title">AI policy</h2><span class="section__note">Change-managed. The AI only proposes; this decides.</span></div><div class="surface"><dl class="defs">
          <dt>Version</dt><dd>${esc(M.summary.policy_version)}, approved by ${esc(pol.approved_by)}</dd>
          <dt>Auto-apply only if</dt><dd>confidence is at least ${Math.round(Number(pol.min_confidence) * 100)}%, the amount is ${A.moneyS(pol.max_auto_amount)} or less${pol.require_exact_tie ? ", it ties exactly to the open invoice" : ""}${pol.require_same_customer ? ", and the invoice belongs to the payer" : ""}</dd>
          <dt>Policy hash</dt><dd class="mono" style="word-break:break-all">${esc(M.summary.policy_hash)}</dd>
          <dt>Last change</dt><dd>${esc((pol.change_log || []).map((c) => `${c.date} by ${c.changed_by}, approved by ${c.approved_by}`).join("; "))}</dd></dl></div></section>`;
      return { title: "Controls", work: true, sub: `${M.summary.controls_total} controls run on every replay.`, body };
    },
  };

  LL.views.events = {
    page(M) {
      const baseN = LL.company.events.length;
      const all = M.scenario.events.map((e, n) => ({ e, n, you: n >= baseN })).filter((x) => x.e.date <= M.today).sort((a, b) => (a.e.date < b.e.date ? -1 : a.e.date > b.e.date ? 1 : a.n - b.n));
      const mine = !!LL.filters.eventsMine;
      const rows = mine ? all.filter((x) => x.you) : all;
      const body = `<div class="filters"><label class="chip"><input type="checkbox" data-onchange="eventsMine" ${mine ? "checked" : ""}> Only my actions</label>
        <button class="btn btn--quiet btn--small" type="button" data-act="undo" ${LL.state.user.length ? "" : "disabled"}>Undo last action</button></div>
        <div class="surface surface--flush">${U.table([
          { label: "Date", cls: "nowrap", html: (x) => A.longDate(x.e.date) }, { label: "Type", html: (x) => esc(x.e.type.replace(/_/g, " ")) },
          { label: "What", cls: "wrap", html: (x) => esc(A.describeEvent(x.e, M)) },
          { label: "Customer", html: (x) => { const c = A.eventCustomer(x.e, M); return c ? esc(M.custName(c)) : ""; } },
          { label: "Added by", html: (x) => (x.you ? U.badge("you", "attention") : "") },
        ], rows, { emptyTitle: "You haven't added anything yet", emptyBody: "Record a payment, usage or a dispute and it will show up here.", rowClass: (x) => (x.you ? "is-attention" : "") })}</div>
        <p class="section__note" style="margin-top:var(--space-3)">${all.length} events up to today. The engine replays this list from the start every time, so the books are always rebuilt from these events.</p>`;
      return { title: "Event log", work: true, sub: "Every event in date order. The engine builds everything else from this list.", body };
    },
  };
  LL.act.eventsMine = (el) => { LL.filters.eventsMine = el.checked; LL.render(); };

  LL.views.about = {
    page() {
      const body = `<div class="surface" style="max-width:720px"><div class="section__head"><h2 class="section__title">What this is</h2></div>
        <p>Northbeam Data, Inc. is a made-up company. Every customer, contract and payment here is synthetic.</p>
        <p style="margin-top:var(--space-3)">The numbers come from the real Ledgerline engine, written in Rust and compiled to WebAssembly. It runs in this browser tab. Nothing leaves your browser: no server, no analytics, no outside fonts or libraries. Your changes are kept in this browser's local storage, and Reset demo clears them.</p>
        <p style="margin-top:var(--space-3)">How it works: the engine replays one list of events (contracts, usage, invoices, payments) from the start, every time you act. Each action adds an event dated today and replays again, which is why the books always tie and why Undo is exact.</p>
        <p style="margin-top:var(--space-3)">Targets on the Overview are illustrative.</p>
        <div class="btn-row" style="margin-top:var(--space-5)"><a class="btn btn--primary" href="${GH}" target="_blank" rel="noopener">Source on GitHub</a><a class="btn btn--quiet" href="../index.html">Ledgerline landing page</a></div></div>`;
      return { title: "About this demo", work: false, sub: "A portfolio piece. Not accounting advice or production software.", body };
    },
  };
})();
