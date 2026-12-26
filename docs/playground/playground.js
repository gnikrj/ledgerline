// Ledgerline playground: runs the real engine (compiled to WebAssembly) in the browser.
// Nothing is sent anywhere. Pick a scenario, break something, and watch the controls respond.
(function () {
  "use strict";
  const DATA = window.LEDGERLINE_DATA;
  const $ = (id) => document.getElementById(id);
  const enc = new TextEncoder(), dec = new TextDecoder();
  let w = null;                 // wasm exports
  let base = null;              // scenario as loaded
  let current = null;           // scenario with breaks applied
  let applied = new Set();
  let lastCaught = new Set();   // exception keys from the unbroken run, to highlight what's new
  let activeTab = "caught";

  const CONTROL_NAMES = {
    "C-01": "Credit check before a contract goes active", "C-02": "Invoices only from a schedule or closed usage period",
    "C-03": "Every journal entry balances", "C-04": "Usage events deduplicated", "C-05": "Bank lines deduplicated; payment applied once",
    "C-06": "Usage rating recomputed", "C-07": "Usage cutoff", "C-08": "Roll-forwards tie to the GL",
    "C-09": "Write-off poster ≠ approver", "C-10": "Reports tie to the GL (IPE)", "C-11": "Ratable schedules sum exactly",
    "C-12": "Trial balance ties at period end", "C-13": "AI auto-apply gate", "C-14": "AI audit trail",
    "C-15": "AI policy change approved", "C-16": "AI accuracy monitored", "C-17": "AI reviewer ≠ policy changer",
    "C-37": "Card thresholds invoiced", "C-38": "Marketplace payouts reconciled", "C-39": "Trial credits earn no revenue",
    "C-40": "Failed card charges followed up", "C-41": "Plan changes apply going forward",
    "C-42": "Metering complete, product to invoice", "C-43": "Unbillable usage held, not dropped",
    "C-44": "Quiet meters noticed", "C-45": "Marketplace metering records accepted",
    "C-46": "New features ready before they bill", "C-47": "Unit conversion and rounding checked",
    "C-48": "Usage invoices reviewed before they go out", "C-49": "Billing accuracy monitored",
  };

  // ---- the "break something" moves ------------------------------------------------------
  const clone = (x) => JSON.parse(JSON.stringify(x));
  const evs = (s) => s.events || [];
  const addDays = (d, n) => new Date(Date.parse(d + "T00:00:00Z") + n * 864e5).toISOString().slice(0, 10);
  const cardCustomers = (s) => new Set((s.customers || []).filter((c) => c.payment_method === "card").map((c) => c.id));
  // the month-end usage invoice a card customer is charged for at the last close
  const cardInvoiceAtLastClose = (s) => {
    const cards = cardCustomers(s), close = evs(s).filter((e) => e.type === "close_period").pop();
    if (!close) return null;
    for (const k of (s.contracts || []).filter((x) => cards.has(x.customer))) {
      const l = k.lines.find((x) => x.kind === "usage" && evs(s).some((e) => e.type === "usage" && e.contract === k.id && e.metric === x.metric && e.date.slice(0, 7) === close.period));
      if (l) return { date: close.date, invoice: `${k.id}-${l.id}-${close.period}` };
    }
    return null;
  };
  const lastDay = (period) => { const [y, m] = period.split("-").map(Number); return new Date(Date.UTC(y, m, 0)).toISOString().slice(0, 10); };

  // a meter that must report every day and has enough readings to take some away
  const dailyMeter = (s) => { const m = (s.meters || []).find((x) => x.daily && evs(s).filter((e) => e.type === "meter_read" && e.meter === x.meter).length > 10); return m && m.meter; };
  // the first usage billed through a cloud marketplace
  const marketplaceUsage = (s) => {
    const ids = (s.customers || []).filter((c) => c.payment_method === "marketplace").map((c) => c.id);
    const ks = (s.contracts || []).filter((k) => ids.includes(k.customer)).map((k) => k.id);
    const svcs = (s.services || []).filter((x) => ks.includes(x.contract)).map((x) => x.service);
    return evs(s).find((e) => (e.type === "usage" && ks.includes(e.contract)) || (e.type === "meter_read" && svcs.includes(e.service)));
  };

  // a flat-priced usage line that bills at the first close, in a scenario that reviews its invoices
  const priceLine = (s) => {
    const close = evs(s).find((e) => e.type === "close_period"), used = (k, l) => evs(s).some((e) => e.type === "usage" && e.contract === k.id && e.metric === l.metric && e.date.startsWith(close.period));
    if (!s.prebill_review || !close) return null;
    for (const k of s.contracts) for (const l of k.lines) if (l.kind === "usage" && l.pricing.type === "flat" && used(k, l)) return { k, l, close };
    return null;
  };
  const BREAKS = [
    { id: "dupPayment", label: "Send a bank line twice", expect: "C-05 should reject the duplicate.",
      can: (s) => evs(s).some((e) => e.type === "payment"),
      apply: (s) => { const i = s.events.findIndex((e) => e.type === "payment"); s.events.splice(i + 1, 0, clone(s.events[i])); } },
    { id: "dupUsage", label: "Send a usage event twice", expect: "C-04 should ignore the duplicate.",
      can: (s) => evs(s).some((e) => e.type === "usage"),
      apply: (s) => { const i = s.events.findIndex((e) => e.type === "usage"); s.events.splice(i + 1, 0, clone(s.events[i])); } },
    { id: "lateUsage", label: "Book usage into a closed month", expect: "C-07 should move it to the next open month and flag it.",
      can: (s) => evs(s).some((e) => e.type === "usage") && evs(s).some((e) => e.type === "close_period" && e.date === lastDay(e.period)),
      apply: (s) => {
        const ci = s.events.findIndex((e) => e.type === "close_period" && e.date === lastDay(e.period));
        const u = s.events.find((e) => e.type === "usage");
        s.events.splice(ci + 1, 0, { date: s.events[ci].date, type: "usage", event_id: "LATE-PLAYGROUND", contract: u.contract, metric: u.metric, quantity: u.quantity });
      } },
    { id: "creditLimit", label: "Cut every credit limit to $1,000", expect: "C-01 should hold contracts on credit review; nothing gets billed.",
      // the credit check weighs committed value; usage-only and marketplace-billed contracts have none to hold
      can: (s) => (s.contracts || []).some((k) => {
        const c = (s.customers || []).find((x) => x.id === k.customer);
        const fixed = k.lines.filter((l) => !["usage", "commit", "promo_credits"].includes(l.kind)).reduce((a, l) => a + Number(l.amount || 0), 0);
        return c && c.payment_method !== "marketplace" && fixed > 1000;
      }),
      apply: (s) => s.customers.forEach((c) => (c.credit_limit = "1000.00")) },
    { id: "sameApprover", label: "Let one person post and approve a write-off", expect: "C-09 should reject it.",
      can: (s) => evs(s).some((e) => e.type === "write_off"),
      apply: (s) => s.events.filter((e) => e.type === "write_off").forEach((e) => (e.approved_by = e.posted_by)) },
    { id: "lowConfidence", label: "Drop the AI's confidence to 60%", expect: "C-13 should send its suggestions to a person.",
      can: (s) => evs(s).some((e) => e.type === "ai_suggestion" && Number(e.confidence) >= Number(DATA.policy.min_confidence) && Number(e.amount) <= Number(DATA.policy.max_auto_amount)),
      apply: (s) => s.events.filter((e) => e.type === "ai_suggestion").forEach((e) => (e.confidence = "0.60")) },
    { id: "backdatePlan", label: "Back-date a plan change two weeks", expect: "C-41 should refuse to reprice the old days: the new plan applies from the day it was asked for.",
      can: (s) => evs(s).some((e) => e.type === "usage" && (s.contracts || []).some((k) => k.id === e.contract && k.lines.some((l) => l.kind === "usage" && l.metric === e.metric))),
      apply: (s) => {
        const u = s.events.filter((e) => e.type === "usage").find((e) => s.contracts.some((k) => k.id === e.contract && k.lines.some((l) => l.kind === "usage" && l.metric === e.metric)));
        const k = s.contracts.find((x) => x.id === u.contract), l = k.lines.find((x) => x.kind === "usage" && x.metric === u.metric);
        const pricing = l.pricing.type === "flat" ? { type: "flat", unit_price: String(Number(l.pricing.unit_price) * 2) } : clone(l.pricing);
        const i = s.events.indexOf(u);
        s.events.splice(i + 1, 0, { date: u.date, type: "change_plan", contract: k.id, line: l.id, effective: addDays(u.date, -14), plan: "Back-dated (playground)", pricing });
      } },
    { id: "shortPayout", label: "Short the marketplace payout by 10%", expect: "C-38 should flag the payout and leave the difference open in AR.",
      can: (s) => evs(s).some((e) => e.type === "marketplace_disbursement"),
      apply: (s) => { const e = s.events.find((x) => x.type === "marketplace_disbursement"); e.amount = (Math.round(Number(e.amount) * 90) / 100).toFixed(2); } },
    { id: "failCharge", label: "Let a card charge fail, then wait three weeks", expect: "Dunning starts; after 14 days C-40 suspends the account and refuses its usage.",
      can: (s) => !evs(s).some((e) => e.type === "charge_failed") && !!cardInvoiceAtLastClose(s),
      apply: (s) => {
        const t = cardInvoiceAtLastClose(s);
        const ci = s.events.findIndex((e) => e.type === "close_period" && e.date === t.date);
        s.events.splice(ci + 1, 0, { date: t.date, type: "charge_failed", invoice: t.invoice });
        s.as_of = addDays(s.as_of > t.date ? s.as_of : t.date, 21);
      } },
    { id: "loseUsage", label: "Lose a day of usage on the way to billing", expect: "C-42 should compare billing with the product's own total and say what is missing.",
      can: (s) => evs(s).some((e) => e.type === "usage"),
      apply: (s) => {
        const u = s.events.find((e) => e.type === "usage"), same = (e) => e.type === "usage" && e.contract === u.contract && e.metric === u.metric && e.date === u.date;
        const total = s.events.filter(same).reduce((a, e) => a + e.quantity, 0), i = s.events.indexOf(u);
        s.events[i] = { date: u.date, type: "source_total", service: u.contract, meter: u.metric, used_on: u.date, quantity: total };
        s.events = s.events.filter((e) => !same(e));
      } },
    { id: "strayService", label: "Start a service nobody tied to a contract", expect: "C-43 should hold its usage: not billed, not dropped.",
      can: (s) => evs(s).some((e) => e.type === "usage" || e.type === "meter_read"),
      apply: (s) => {
        const i = s.events.findIndex((e) => e.type === "usage" || e.type === "meter_read"), u = s.events[i];
        s.events.splice(i + 1, 0, { date: u.date, type: "meter_read", event_id: "STRAY-PLAYGROUND", service: "svc-unregistered", meter: u.meter || u.metric, quantity: u.quantity });
      } },
    { id: "quietMeter", label: "Take a storage meter offline for two days", expect: "C-44 should notice the silence. Storage is billed every day, so no reading means a broken meter.",
      can: (s) => !!dailyMeter(s),
      apply: (s) => {
        const m = dailyMeter(s), reads = s.events.filter((e) => e.type === "meter_read" && e.meter === m), days = reads.slice(7, 9).map((e) => e.date);
        s.events = s.events.filter((e) => !(e.type === "meter_read" && e.meter === m && days.includes(e.date)));
      } },
    { id: "rejectRecord", label: "Have the marketplace reject a usage record", expect: "C-45 should flag it with its value: the marketplace won't pay for usage it never accepted.",
      can: (s) => !!marketplaceUsage(s),
      apply: (s) => {
        const u = marketplaceUsage(s), i = s.events.indexOf(u);
        const k = u.contract || s.services.find((x) => x.service === u.service).contract;
        const metric = u.metric || s.meters.find((m) => m.meter === u.meter).metric;
        s.events.splice(i + 1, 0, { date: u.date, type: "metering_rejected", contract: k, metric, used_on: u.date, reason: "customer id not recognized (playground)" });
      } },
    { id: "wrongPrice", label: "Type a wrong price into billing", expect: "C-48 should hold the invoice before the customer sees it. A wrong price can't be released, only corrected.",
      can: (s) => !!priceLine(s),
      apply: (s) => {
        const { k, l, close } = priceLine(s), i = s.events.indexOf(close);
        s.events.splice(i, 0, { date: close.date, type: "load_price", contract: k.id, line: l.id, effective: close.period + "-01", pricing: { type: "flat", unit_price: String(Number(l.pricing.unit_price) * 10) }, by: "Billing analyst (playground)" });
      } },
    { id: "launchEarly", label: "Launch a new feature before it is tested", expect: "C-46 should refuse the launch and say what is missing.",
      can: (s) => evs(s).some((e) => e.type === "register_capability"),
      apply: (s) => { const i = s.events.findIndex((e) => e.type === "register_capability"), e = s.events[i]; s.events.splice(i + 1, 0, { date: e.date, type: "go_live", capability: e.capability }); } },
  ];

  // ---- engine -----------------------------------------------------------------------------
  function runEngine(scenario, asOf) {
    const req = enc.encode(JSON.stringify({ scenario, policy: DATA.policy, as_of: asOf || null }));
    const p = w.alloc(req.length);
    new Uint8Array(w.memory.buffer, p, req.length).set(req);
    const n = w.run(p, req.length);
    w.dealloc(p, req.length);
    return JSON.parse(dec.decode(new Uint8Array(w.memory.buffer, w.out_ptr(), n)));
  }

  // ---- rendering --------------------------------------------------------------------------
  const esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]));
  const isNum = (s) => /^-?\d[\d,]*(\.\d+)?$/.test(String(s));
  const money = (s) => Number(s).toLocaleString("en-US", { minimumFractionDigits: 2, maximumFractionDigits: 2 });

  function table(header, rows, opts = {}) {
    if (!rows.length) return `<p class="pg-empty">${opts.empty || "Nothing here."}</p>`;
    const th = header.map((h) => `<th${opts.numCols && opts.numCols.includes(h) ? ' class="num"' : ""}>${esc(h.replace(/_/g, " "))}</th>`).join("");
    const tr = rows.map((r, i) => `<tr${opts.hot && opts.hot(r, i) ? ' class="hot"' : ""}>${r.map((c, j) => {
      const num = opts.numCols && opts.numCols.includes(header[j]) && isNum(c);
      return `<td${num ? ' class="num"' : ""}>${esc(num ? money(c) : c)}</td>`;
    }).join("")}</tr>`).join("");
    return `<div class="pg-scroll"><table><thead><tr>${th}</tr></thead><tbody>${tr}</tbody></table></div>`;
  }

  const excKey = (r) => r.join("|");

  function render(out) {
    if (!out.ok) { $("pg-status").innerHTML = `<div class="pg-banner bad">The engine refused this input: ${esc(out.error)}</div>`; $("pg-body").innerHTML = ""; return; }
    const s = out.summary, t = out.tables;
    const held = s.controls_total - s.controls_failed;
    const caughtRows = t.exceptions.rows.filter((r) => r[1] !== "note");
    const notes = t.exceptions.rows.filter((r) => r[1] === "note");
    const ties = s.tb_ties ? `ties: debits $${money(s.tb_debits)} = credits $${money(s.tb_credits)}` : "does NOT tie";
    $("pg-status").innerHTML = `
      <div class="pg-banner ${s.controls_failed ? "bad" : "good"}">
        <b>${held} of ${s.controls_total} controls held.</b>
        ${caughtRows.length ? `${caughtRows.length} potential defect${caughtRows.length > 1 ? "s" : ""} caught.` : "No potential defects in this run."}
        Trial balance ${ties} as of ${s.as_of}.
      </div>
      <p class="pg-sub">${s.entries} journal entries. Expected results in the scenario file: ${s.checks_passed}/${s.checks_counted}${applied.size ? " (your changes can make some of these differ; the point is that the controls still hold)" : ""}.</p>`;

    const tabs = {
      caught: { label: `Caught (${caughtRows.length})`, html: () =>
        table(["date", "kind", "control", "reference", "detail"], caughtRows, { empty: "Nothing caught. Try breaking something above.", hot: (r) => !lastCaught.has(excKey(r)) && applied.size > 0 })
        + (notes.length ? `<p class="pg-sub" style="margin-top:12px">Engine notes:</p>` + table(["date", "kind", "control", "reference", "detail"], notes) : "") },
      journal: { label: "Journal", html: () => table(t.journal.header, t.journal.rows, { numCols: ["debit", "credit"] }) },
      tb: { label: "Trial balance", html: () => table(t.trial_balance.header, t.trial_balance.rows, { numCols: ["debit", "credit"] }) },
      invoices: { label: "Invoices", html: () => table(t.invoices.header, t.invoices.rows, { numCols: ["amount", "prepaid_credit_applied", "open_ar", "open_deduction", "credited", "written_off"] }) },
      controls: { label: "Controls", html: () => table(["control", "what it checks", "items tested", "potential defects caught", "result"],
        t.control_results.rows.map((r) => [r[0], CONTROL_NAMES[r[0]] || "", r[2], r[3], r[4]]), { hot: (r) => r[3] !== "0" }) },
      ai: { label: "AI log", html: () => table(["date", "payment", "invoice", "amount", "confidence", "gate", "why", "outcome"],
        t.ai_log.rows.map((r) => [r[0], r[1], r[2], r[3], r[4], r[8], r[9], r[11]]), { empty: "No AI suggestions in this scenario. Try S18 or S19." }) },
      checks: { label: "Expected results", html: () => table(t.checks.header, t.checks.rows, { hot: (r) => r[3] === "Fail" }) },
    };
    $("pg-tabs").innerHTML = Object.entries(tabs).map(([k, v]) => `<button type="button" data-tab="${k}" class="${k === activeTab ? "on" : ""}">${esc(v.label)}</button>`).join("");
    $("pg-body").innerHTML = tabs[activeTab].html();
    $("pg-tabs").onclick = (e) => { const k = e.target.dataset.tab; if (k) { activeTab = k; render(out); } };
  }

  // ---- controls ---------------------------------------------------------------------------
  function datesOf(s) {
    const ds = evs(s).map((e) => e.date).concat((s.contracts || []).map((c) => c.signed)).filter(Boolean).sort();
    return { first: ds[0] || s.as_of, last: s.as_of };
  }
  const dayDiff = (a, b) => Math.round((Date.parse(b) - Date.parse(a)) / 864e5);

  function asOfValue() {
    const { first, last } = datesOf(current);
    const v = Number($("pg-asof").value), max = Number($("pg-asof").max);
    return v >= max ? null : addDays(first, v);
  }

  function rerun() {
    const asOf = asOfValue();
    $("pg-asof-label").textContent = asOf ? `${asOf} (replaying history up to this date)` : `${current.as_of} (the scenario's end)`;
    $("pg-json").value = JSON.stringify(current, null, 2);
    render(runEngine(current, asOf));
  }

  function renderBreaks() {
    $("pg-breaks").innerHTML = BREAKS.map((b) => {
      const ok = b.can(base);
      return `<button type="button" class="pg-break${applied.has(b.id) ? " on" : ""}" data-b="${b.id}" ${ok ? "" : "disabled"} title="${ok ? esc(b.expect) : "Not applicable to this scenario"}">${esc(b.label)}</button>`;
    }).join("") + `<button type="button" class="pg-reset" data-b="reset">Reset</button>`;
    const last = [...applied].pop();
    const b = BREAKS.find((x) => x.id === last);
    $("pg-expect").textContent = b ? `What should happen: ${b.expect}` : "Pick something to break. The controls should catch it, and the books should still balance.";
  }

  function load(idx) {
    base = clone(DATA.scenarios[idx]);
    current = clone(base);
    applied = new Set();
    const d = base.description || "";
    const why = d.indexOf("Why it matters");
    const firstSentence = d.split(/(?<=\.)\s/)[0];
    const short = why >= 0 ? d.slice(why) : firstSentence;
    $("pg-desc").innerHTML = `${esc(short)} <details class="pg-math"><summary>Show the arithmetic</summary>${esc(d)}</details>`;
    const { first, last } = datesOf(base);
    const span = Math.max(1, dayDiff(first, last));
    $("pg-asof").max = span; $("pg-asof").value = span;
    const out = runEngine(base, null);
    lastCaught = new Set(out.ok ? out.tables.exceptions.rows.map(excKey) : []);
    renderBreaks();
    rerun();
  }

  function applyBreaks() {
    current = clone(base);
    for (const b of BREAKS) if (applied.has(b.id)) b.apply(current);
    renderBreaks();
    rerun();
  }

  async function init() {
    const sel = $("pg-scenario");
    sel.innerHTML = DATA.scenarios.map((s, i) => `<option value="${i}">${esc(s.id)} · ${esc(s.title)}</option>`).join("");
    try {
      const resp = await fetch("playground/ledgerline.wasm?v=5");
      if (!resp.ok) throw new Error("HTTP " + resp.status);
      const { instance } = await WebAssembly.instantiate(await resp.arrayBuffer(), {});
      w = instance.exports;
    } catch (e) {
      $("pg-status").innerHTML = `<div class="pg-banner bad">Couldn't load the engine (${esc(e.message)}). If you opened this file directly, serve the folder over http instead.</div>`;
      return;
    }
    sel.onchange = () => load(Number(sel.value));
    $("pg-breaks").onclick = (e) => {
      const id = e.target.dataset && e.target.dataset.b;
      if (!id) return;
      if (id === "reset") applied.clear(); else if (applied.has(id)) applied.delete(id); else applied.add(id);
      applyBreaks();
    };
    $("pg-asof").oninput = rerun;
    $("pg-run-json").onclick = () => {
      try { current = JSON.parse($("pg-json").value); } catch (e) { $("pg-status").innerHTML = `<div class="pg-banner bad">That isn't valid JSON: ${esc(e.message)}</div>`; return; }
      render(runEngine(current, asOfValue()));
    };
    const start = DATA.scenarios.findIndex((s) => s.id === "S20");
    sel.value = String(Math.max(0, start));
    load(Number(sel.value));
  }

  init();
})();
