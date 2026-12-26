// Ledgerline console: pure logic shared by the browser app and the Node smoke test.
// Nothing here does accounting. It builds scenario events, calls the engine, and
// sums / filters / formats the engine's own tables.
(function (root) {
  "use strict";
  const A = {};

  // ---- engine ---------------------------------------------------------------------------
  // `w` = the wasm exports (alloc, dealloc, run, out_ptr, memory). Reads the reply AFTER run,
  // because memory can grow during the call.
  A.runner = function (w, policy) {
    const enc = new TextEncoder(), dec = new TextDecoder();
    return function run(scenario, asOf) {
      const req = enc.encode(JSON.stringify({ scenario, policy, as_of: asOf || null }));
      const p = w.alloc(req.length);
      new Uint8Array(w.memory.buffer, p, req.length).set(req);
      const n = w.run(p, req.length);
      w.dealloc(p, req.length);
      return JSON.parse(dec.decode(new Uint8Array(w.memory.buffer, w.out_ptr(), n)));
    };
  };

  // ---- dates and money (formatting only) -----------------------------------------------------
  const MONTHS = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
  A.MONTHS = MONTHS;
  A.addDays = (d, n) => new Date(Date.parse(d + "T00:00:00Z") + n * 864e5).toISOString().slice(0, 10);
  A.dayDiff = (a, b) => Math.round((Date.parse(b + "T00:00:00Z") - Date.parse(a + "T00:00:00Z")) / 864e5);
  A.monthOf = (d) => d.slice(0, 7);
  A.monthEnd = (m) => { const [y, mo] = m.split("-").map(Number); return new Date(Date.UTC(y, mo, 0)).toISOString().slice(0, 10); };
  // Move a whole scenario N months along the calendar, so the demo reads as current.
  // Month-ends stay month-ends; other days keep their day of month (clamped to the month's length).
  // Rewrites every YYYY-MM-DD date, every YYYY-MM period, and the -YYYY-MM inside invoice ids.
  A.shiftMonth = (m, n) => { const [y, mo] = m.split("-").map(Number); const t = y * 12 + (mo - 1) + n; return `${Math.floor(t / 12)}-${String((t % 12) + 1).padStart(2, "0")}`; };
  A.shiftDate = (d, n) => {
    const m = d.slice(0, 7), day = Number(d.slice(8, 10)), to = A.shiftMonth(m, n), end = A.monthEnd(to);
    if (d === A.monthEnd(m)) return end;
    return `${to}-${String(Math.min(day, Number(end.slice(8, 10)))).padStart(2, "0")}`;
  };
  A.monthsBetween = (a, b) => { const [y1, m1] = a.split("-").map(Number), [y2, m2] = b.split("-").map(Number); return (y2 - y1) * 12 + (m2 - m1); };
  A.shiftScenario = (sc, n) => {
    if (!n) return sc;
    const fix = (v) => {
      if (typeof v === "string") {
        if (/^\d{4}-\d{2}-\d{2}$/.test(v)) return A.shiftDate(v, n);
        if (/^\d{4}-\d{2}$/.test(v)) return A.shiftMonth(v, n);
        return v.replace(/-(\d{4}-\d{2})(-S\d+)?$/, (_, ym, seg) => "-" + A.shiftMonth(ym, n) + (seg || ""));
      }
      if (Array.isArray(v)) return v.map(fix);
      if (v && typeof v === "object") { const o = {}; for (const k of Object.keys(v)) o[k] = k === "description" ? v[k] : fix(v[k]); return o; }
      return v;
    };
    return fix(sc);
  };
  A.monthName = (m) => MONTHS[Number(m.slice(5, 7)) - 1];
  A.monthLabel = (m) => A.monthName(m) + " " + m.slice(0, 4);
  A.nextMonth = (m) => { const [y, mo] = m.split("-").map(Number); return mo === 12 ? `${y + 1}-01` : `${y}-${String(mo + 1).padStart(2, "0")}`; };
  A.quarterStart = (d) => { const y = d.slice(0, 4), m = Number(d.slice(5, 7)); return `${y}-${String(Math.floor((m - 1) / 3) * 3 + 1).padStart(2, "0")}-01`; };
  A.longDate = (d) => { const [y, m, dd] = d.split("-").map(Number); return `${MONTHS[m - 1].slice(0, 3)} ${dd}, ${y}`; };

  A.cents = (s) => { if (s === "" || s == null) return 0; const n = Math.round(Number(String(s).replace(/,/g, "")) * 100); return Number.isFinite(n) ? n : 0; };
  A.money = (c, opts) => {
    const neg = c < 0, v = Math.abs(c) / 100;
    const s = "$" + v.toLocaleString("en-US", { minimumFractionDigits: 2, maximumFractionDigits: 2 });
    return neg ? (opts && opts.paren ? `(${s})` : "-" + s) : s;
  };
  A.money0 = (c) => (c < 0 ? "-$" : "$") + Math.round(Math.abs(c) / 100).toLocaleString("en-US");
  A.moneyS = (s) => A.money(A.cents(s));
  A.sum = (arr, f) => arr.reduce((a, x) => a + f(x), 0);

  // Validate an amount typed by a person. Returns {ok, value:"1234.50"} or {ok:false, msg}.
  A.parseMoney = (raw) => {
    const s = String(raw == null ? "" : raw).trim().replace(/[$,\s]/g, "");
    if (!s) return { ok: false, msg: "Enter an amount, for example 5,000.00." };
    if (!/^\d+(\.\d{1,2})?$/.test(s)) return { ok: false, msg: "Use a positive number with up to two decimals, for example 5000.00." };
    if (Number(s) <= 0) return { ok: false, msg: "The amount must be more than zero." };
    return { ok: true, value: Number(s).toFixed(2) };
  };

  // ---- tables ------------------------------------------------------------------------------------
  A.rows = (t) => t.rows.map((r) => Object.fromEntries(t.header.map((h, i) => [h, r[i]])));
  A.tablesOf = (out) => { const T = {}; for (const k of Object.keys(out.tables)) T[k] = A.rows(out.tables[k]); return T; };

  A.CONTROL_NAMES = {
    "C-01": "Credit check before a contract goes active", "C-02": "Invoices only from a schedule or closed usage period",
    "C-03": "Every journal entry balances", "C-04": "Usage events deduplicated", "C-05": "Bank lines deduplicated; payment applied once",
    "C-06": "Usage rating recomputed", "C-07": "Usage cutoff", "C-08": "Roll-forwards tie to the GL",
    "C-09": "Write-off poster is not the approver", "C-10": "Reports tie to the GL", "C-11": "Ratable schedules sum exactly",
    "C-12": "Trial balance ties at period end", "C-13": "AI auto-apply gate", "C-14": "AI audit trail",
    "C-15": "AI policy change approved", "C-16": "AI accuracy monitored", "C-17": "AI reviewer is not the policy changer",
    "C-37": "Card thresholds invoiced", "C-38": "Marketplace payouts reconciled", "C-39": "Trial credits earn no revenue",
    "C-40": "Failed card charges followed up", "C-41": "Plan changes apply going forward",
    "C-42": "Metering complete, product to invoice", "C-43": "Unbillable usage held, not dropped",
    "C-44": "Quiet meters noticed", "C-45": "Marketplace metering records accepted",
    "C-46": "New features ready before they bill", "C-47": "Unit conversion and rounding checked",
    "C-48": "Usage invoices reviewed before they go out", "C-49": "Billing accuracy monitored",
  };
  A.COMPILER_ENFORCED = ["C-01", "C-02", "C-03", "C-05", "C-46", "C-48"];
  A.STREAMS = [
    ["SubscriptionRevenue", "Subscription"], ["UsageRevenue", "Usage"], ["ServicesRevenue", "Services"],
    ["DataLicenseRevenue", "Data license"], ["DataAccessRevenue", "Data access"], ["BreakageRevenue", "Breakage"],
  ];

  // ---- event builders: exactly what the UI appends ----------------------------------------------
  const E = (date, type, f) => Object.assign({ date, type }, f);
  A.ev = {
    payment: (date, f) => { const e = E(date, "payment", { payment_id: f.payment_id, customer: f.customer, amount: f.amount, remittance: f.remittance || [] }); if (f.reason) e.reason = f.reason; return e; },
    match: (date, f) => E(date, "match", { payment_id: f.payment_id, invoice: f.invoice }),
    review: (date, f) => E(date, "review", { payment_id: f.payment_id, invoice: f.invoice, decision: f.decision, reviewer: f.reviewer }),
    usage: (date, f) => E(date, "usage", { event_id: f.event_id, contract: f.contract, metric: f.metric, quantity: f.quantity }),
    dispute: (date, f) => E(date, "dispute", { invoice: f.invoice, reason: f.reason }),
    resolve: (date, f) => { const e = E(date, "resolve_dispute", { invoice: f.invoice, outcome: f.outcome }); if (f.amount) e.amount = f.amount; return e; },
    writeOff: (date, f) => E(date, "write_off", { invoice: f.invoice, amount: f.amount, posted_by: f.posted_by, approved_by: f.approved_by }),
    meterRead: (date, f) => E(date, "meter_read", { event_id: f.event_id, service: f.service, meter: f.meter, quantity: f.quantity, used_on: f.used_on || date }),
    registerService: (date, f) => E(date, "register_service", { service: f.service, contract: f.contract }),
    meteringAccepted: (date, f) => E(date, "metering_accepted", { contract: f.contract, metric: f.metric, used_on: f.used_on }),
    close: (date, f) => E(date, "close_period", { period: f.period }),
    releaseDraft: (date, f) => E(date, "release_draft", { invoice: f.invoice, by: f.by, reason: f.reason }),
    correctDraft: (date, f) => E(date, "correct_draft", { invoice: f.invoice, by: f.by, root_cause: f.root_cause, reason: f.reason }),
    loadPrice: (date, f) => E(date, "load_price", { contract: f.contract, line: f.line, effective: f.effective, pricing: f.pricing, by: f.by }),
    capabilityRating: (date, f) => { const { date: _d, type: _t, ...rest } = f; return E(date, "set_capability_rating", rest); },
    billingTest: (date, f) => E(date, "add_billing_test", { test_id: f.test_id, capability: f.capability, readings: f.readings.map((quantity) => ({ quantity, used_on: date })), expected: { quantity_billed: f.quantity, amount: f.amount } }),
    revenueSignoff: (date, f) => E(date, "revenue_signoff", { capability: f.capability, by: f.by, note: f.note }),
    goLive: (date, f) => E(date, "go_live", { capability: f.capability }),
    creditApprove: (date, f) => E(date, "credit_approve", { contract: f.contract, approved_by: f.approved_by }),
  };

  A.nextPaymentId = (existingIds) => {
    let max = 1000;
    for (const id of existingIds) { const m = /^P-(\d+)$/.exec(id); if (m) max = Math.max(max, Number(m[1])); }
    return "P-" + (max + 1);
  };

  A.buildScenario = (base, userEvents, today) => {
    const sc = JSON.parse(JSON.stringify(base));
    sc.events = sc.events.concat(userEvents.map((u) => JSON.parse(JSON.stringify(u.ev))));
    sc.as_of = today;
    return sc;
  };

  // ---- derived view of one engine run --------------------------------------------------------------
  A.model = function (out, scenario, today) {
    const T = A.tablesOf(out);
    const M = { out, T, today, summary: out.summary, scenario };
    const inv = T.invoices;
    M.customers = scenario.customers;
    M.custById = Object.fromEntries(scenario.customers.map((c) => [c.id, c]));
    M.custName = (id) => (M.custById[id] ? M.custById[id].name : id);
    M.contractById = Object.fromEntries(scenario.contracts.map((k) => [k.id, k]));
    M.contractRows = Object.fromEntries(T.contracts.map((k) => [k.contract, k]));
    M.invById = Object.fromEntries(inv.map((i) => [i.invoice, i]));

    M.openAR = A.sum(inv, (i) => A.cents(i.open_ar));
    M.deductions = A.sum(inv, (i) => A.cents(i.open_deduction));
    // DSO, the engine's definition: (AR + deductions) / invoices dated in the trailing 90 days x 90.
    const from = A.addDays(today, -90);
    const billings = A.sum(inv.filter((i) => i.invoice_date > from && i.invoice_date <= today), (i) => A.cents(i.amount));
    M.dso = billings ? Math.round(((M.openAR + M.deductions) * 90 / billings) * 10) / 10 : null;

    // trial balance as of today: the last as_of block
    const tbAll = T.trial_balance;
    const lastAsOf = tbAll.length ? tbAll.map((r) => r.as_of).sort().pop() : today;
    M.tb = tbAll.filter((r) => r.as_of === lastAsOf);
    M.tbTotal = M.tb.find((r) => r.account.startsWith("TOTAL"));
    M.tbRows = M.tb.filter((r) => !r.account.startsWith("TOTAL"));
    M.tbTies = !!M.tbTotal && M.tbTotal.account.includes("ties") && !M.tbTotal.account.includes("NOT");
    const bal = (acct, side) => { const r = M.tbRows.find((x) => x.account === acct); return r ? A.cents(r[side]) : 0; };
    M.deferred = bal("DeferredRevenue", "credit");
    M.unbilled = bal("UnbilledReceivable", "debit");
    M.gl = (acct) => bal(acct, "debit") - bal(acct, "credit");

    M.payments = T.payments;
    M.unappliedPayments = T.payments.filter((p) => A.cents(p.unapplied) > 0);
    M.unapplied = A.sum(M.unappliedPayments, (p) => A.cents(p.unapplied));

    // revenue by stream and month, straight from the journal
    const rev = {}; const months = new Set();
    for (const j of T.journal) {
      if (!/Revenue$/.test(j.account)) continue;
      if (j.account === "DeferredRevenue" || j.account === "UnbilledReceivable") continue;
      const m = j.date.slice(0, 7); months.add(m);
      rev[j.account] = rev[j.account] || {};
      rev[j.account][m] = (rev[j.account][m] || 0) + A.cents(j.credit) - A.cents(j.debit);
    }
    M.revByStream = rev;
    M.revMonths = [...months].sort();
    const revIn = (lo, hi) => A.sum(T.journal.filter((j) => /Revenue$/.test(j.account) && j.account !== "DeferredRevenue" && j.date >= lo && j.date <= hi), (j) => A.cents(j.credit) - A.cents(j.debit));
    M.revMonth = revIn(A.monthOf(today) + "-01", today);
    M.revQtd = revIn(A.quarterStart(today), today);

    // aging
    M.aging = T.aging.filter((r) => r.customer !== "TOTAL");
    M.bucketTotals = {};
    for (const b of ["Current", "1-30", "31-60", "61-90", "90+"]) M.bucketTotals[b] = A.sum(M.aging.filter((r) => r.bucket === b), (r) => A.cents(r.amount));
    M.pastDue = M.aging.filter((r) => Number(r.days_past_due) > 0);

    // months and closes
    M.closedMonths = new Set(scenario.events.filter((e) => e.type === "close_period" && e.date <= today).map((e) => e.period));
    const first = scenario.events.map((e) => e.date).concat(scenario.contracts.map((k) => k.signed)).sort()[0] || today;
    M.months = [];
    for (let m = A.monthOf(first); m <= A.monthOf(today); m = A.nextMonth(m)) {
      const end = A.monthEnd(m);
      const status = M.closedMonths.has(m) ? "closed" : today >= end ? "ready" : "open";
      M.months.push({ month: m, end, status, pastEnd: !M.closedMonths.has(m) && end < today });
    }
    M.nextToClose = M.months.find((x) => x.status !== "closed");

    // AI review queue
    M.ai = T.ai_log;
    M.aiPending = T.ai_log.filter((r) => r.gate_decision === "review" && /pending/.test(r.outcome));

    // exceptions
    M.exceptions = T.exceptions;
    M.caught = T.exceptions.filter((e) => e.kind === "control exception caught");
    M.holds = T.contracts.filter((k) => k.status === "credit_hold");
    M.controls = T.control_results;
    M.controlsFailed = out.summary.controls_failed;
    return M;
  };

  // Usage numbers for the Overview and Analytics. Dollars are UsageRevenue in the journal (so usage paid for
  // with prepaid credits counts); volumes are the readings that were billed. Whole closed months only.
  A.usage = (M) => {
    const rev = {}, volume = {};
    for (const j of M.T.journal) {
      if (j.account !== "UsageRevenue") continue;
      // a credit memo's source is CM-<invoice>, so find the part that names a contract
      const k = M.contractById[(j.source + " " + j.memo).split(/[\s-]+/).find((x) => M.contractById[x])], c = k ? k.customer : "", m = j.date.slice(0, 7);
      (rev[c] = rev[c] || {})[m] = (rev[c][m] || 0) + A.cents(j.credit) - A.cents(j.debit);
    }
    const months = [...M.closedMonths].sort(), last = months[months.length - 1] || null, then = last && months.includes(A.shiftMonth(last, -3)) ? A.shiftMonth(last, -3) : null;
    const prev = last && months.includes(A.shiftMonth(last, -1)) ? A.shiftMonth(last, -1) : null;
    for (const r of M.T.meter_readings || []) {
      const m = r.used_on.slice(0, 7);
      if ((r.stage !== "invoiced" && r.stage !== "open") || !months.includes(m)) continue;
      (volume[r.metric] = volume[r.metric] || {})[m] = (volume[r.metric][m] || 0) + Number(r.quantity);
    }
    const at = (c, m) => (m && rev[c] && rev[c][m]) || 0, all = (m) => A.sum(Object.keys(rev), (c) => at(c, m));
    const totalRev = (m) => A.sum(Object.keys(M.revByStream), (a) => M.revByStream[a][m] || 0);
    const same = Object.keys(rev).filter((c) => at(c, last) > 0 && at(c, then) > 0);
    const sameThen = A.sum(same, (c) => at(c, then));
    const credits = {};
    for (const p of M.T.credit_pools || []) if (p.kind === "prepaid" && p.expired !== "true" && M.contractById[p.contract]) { const c = M.contractById[p.contract].customer; credits[c] = (credits[c] || 0) + A.cents(p.remaining); }
    const open = (M.T.meter_exceptions || []).filter((r) => r.status === "open" && !A.launchHold(r));
    return {
      months, last, prev, then, volume, same, all,
      revenue: last ? all(last) : 0, share: last && totalRev(last) ? all(last) / totalRev(last) : null,
      growth: sameThen ? A.sum(same, (c) => at(c, last)) / sameThen - 1 : null,
      customers: Object.keys(rev).map((c) => ({ id: c, now: at(c, last), then: at(c, then), series: months.map((m) => at(c, m)), credits: c in credits ? credits[c] : null })).filter((r) => r.now || r.then).sort((a, b) => b.now - a.now),
      unbilled: A.sum(open, (r) => A.cents(r.value)), toWork: open.length,
    };
  };

  // "Play the month": one day of each usage meter still running, at its daily rate in its latest seeded month.
  // Card customers and marketplaces send usage by contract; the newer meters send readings by service.
  // A customer whose usage for the open month is already in the company file is left alone.
  A.playRates = (co) => {
    const now = A.monthOf(co.as_of), last = A.shiftMonth(now, -1), days = Number(A.monthEnd(last).slice(8, 10)), by = new Map(), sent = new Map();
    const services = new Set((co.services || []).map((s) => s.service));
    for (const e of co.events) {
      const m = A.monthOf(e.used_on || e.date), into = m === last ? by : m === now ? sent : null;
      if (!into || !(e.type === "usage" || (e.type === "meter_read" && services.has(e.service)))) continue;
      const key = [e.type, e.contract || e.service, e.metric || e.meter].join("|");
      into.set(key, (into.get(key) || 0) + e.quantity);
    }
    return [...by].filter(([key, q]) => (sent.get(key) || 0) < q / 2).map(([key, q]) => { const [type, of, meter] = key.split("|"); return { type, of, meter, perDay: Math.round(q / days) }; });
  };
  A.playDay = (rates, day) => rates.map((r, i) => (r.type === "usage"
    ? A.ev.usage(day, { event_id: `PLAY-${day}-${i}`, contract: r.of, metric: r.meter, quantity: r.perDay })
    : A.ev.meterRead(day, { event_id: `PLAY-${day}-${i}`, service: r.of, meter: r.meter, quantity: r.perDay })));

  // Drafts the pre-bill review is holding, and launch-kit holds (which are deliberate, not a problem to work).
  A.drafts = (M) => (M.T.prebill_review || []).filter((r) => r.status === "in review");
  A.launchHold = (r) => r.kind === "held" && /capability is not live/.test(r.detail);
  // The rating in force for a capability: the last one entered.
  A.ratingOf = (M, capability) => M.scenario.events.filter((e) => e.type === "set_capability_rating" && e.capability === capability && e.date <= M.today).sort((a, b) => (a.date < b.date ? -1 : a.date > b.date ? 1 : 0)).pop() || null;
  // The events that would fix what a draft is held for: load the contract's own price, or ask for missing usage.
  A.draftFix = (M, r, by, seq) => {
    const events = [], text = [], checks = r.checks.split("; "), month = r.period.slice(0, 7);
    const k = M.contractById[r.contract], line = k && k.lines.find((l) => l.id === r.line);
    let cause = "", reason = "";
    if (line && checks.includes("rate check")) {
      const plan = M.scenario.events.filter((e) => e.type === "change_plan" && e.contract === k.id && e.line === line.id && e.effective <= r.drafted_on).sort((a, b) => (a.effective < b.effective ? -1 : 1)).pop();
      events.push(A.ev.loadPrice(M.today, { contract: k.id, line: line.id, effective: month + "-01", pricing: (plan || line).pricing, by: by || "Billing manager" }));
      text.push("This puts back the price in the signed contract."); cause = "wrong price loaded"; reason = "Put back the contract price; no amendment supports the other one";
    }
    if (line && checks.includes("incomplete usage")) {
      const gaps = (M.T.meter_exceptions || []).filter((x) => x.kind === "gap" && x.status === "open" && x.service === r.contract && x.meter === line.metric && A.monthOf(x.usage_date) === month && Number(x.quantity) > 0);
      gaps.forEach((x, i) => events.push(A.ev.meterRead(M.today, { event_id: `RE-${x.service}-${x.usage_date}-${(seq || 0) + 1 + i}`, service: x.service, meter: x.meter, quantity: Number(x.quantity), used_on: x.usage_date })));
      if (gaps.length) { text.push(`This asks the product to resend ${A.sum(gaps, (x) => Number(x.quantity)).toLocaleString("en-US")} missing units, worth ${A.money(A.sum(gaps, (x) => A.cents(x.value)))}.`); cause = cause || "readings missing"; reason = reason || "The product resent the missing usage"; }
    }
    return { events, text: text.join(" "), cause, reason };
  };

  // Which customer does an event belong to?
  A.eventCustomer = (e, M) => {
    if (e.customer) return e.customer;
    const k = e.contract || (e.invoice ? e.invoice.split("-")[0] : null);
    if (k && M.contractById[k]) return M.contractById[k].customer;
    if (e.payment_id) { const p = M.payments.find((x) => x.payment_id === e.payment_id); if (p) return p.customer; }
    return null;
  };

  A.describeEvent = (e, M) => {
    const c = (id) => (M && M.custName ? M.custName(id) : id);
    switch (e.type) {
      case "payment": return `Payment ${e.payment_id} from ${c(e.customer)}, ${A.moneyS(e.amount)}${e.remittance && e.remittance.length ? ", for " + e.remittance.join(", ") : ", no remittance"}${e.reason ? ` (short-pay: ${e.reason})` : ""}`;
      case "match": return `Matched ${e.payment_id} to ${e.invoice}`;
      case "review": return `${e.decision === "approve" ? "Approved" : "Rejected"} AI match ${e.payment_id} to ${e.invoice}, reviewer ${e.reviewer}`;
      case "ai_suggestion": return `AI suggested ${e.payment_id} to ${e.invoice}, confidence ${Math.round(Number(e.confidence) * 100)}%`;
      case "usage": return `Usage ${e.event_id}: ${Number(e.quantity).toLocaleString("en-US")} ${e.metric} on ${e.contract}`;
      case "meter_read": return `Reading ${e.event_id}: ${Number(e.quantity).toLocaleString("en-US")} ${e.meter} from ${e.service}, used ${e.used_on || e.date}`;
      case "source_total": return `Product total for ${e.service} ${e.meter} on ${e.used_on}: ${Number(e.quantity).toLocaleString("en-US")}`;
      case "register_service": return `Service ${e.service} registered to ${e.contract}`;
      case "map_meter": return `Meter ${e.meter} priced as ${e.metric}`;
      case "metering_rejected": return `Marketplace rejected the ${e.used_on} ${e.metric} record for ${e.contract}: ${e.reason}`;
      case "metering_accepted": return `Marketplace accepted the ${e.used_on} ${e.metric} record for ${e.contract}`;
      case "dispute": return `Dispute opened on ${e.invoice}: ${e.reason}`;
      case "resolve_dispute": return `Dispute on ${e.invoice} resolved as ${e.outcome}${e.amount ? ", " + A.moneyS(e.amount) : ""}`;
      case "write_off": return `Write-off of ${A.moneyS(e.amount)} on ${e.invoice}, posted by ${e.posted_by}, approved by ${e.approved_by}`;
      case "close_period": return `Closed ${A.monthLabel(e.period)}`;
      case "provision": return `Provisioned ${e.contract}`;
      case "services_complete": return `Services complete on ${e.contract}-${e.line}`;
      case "deliver_data": return `Data delivered on ${e.contract}-${e.line}`;
      case "credit_approve": return `Credit hold on ${e.contract} released by ${e.approved_by}`;
      case "modify": return `Changed ${e.contract}-${e.line} to ${A.moneyS(e.new_amount)} from ${e.effective}`;
      case "change_plan": return `Plan change on ${e.contract}-${e.line} to ${e.plan} from ${e.effective}`;
      case "charge_failed": return `Card charge failed on ${e.invoice}`;
      case "charge_retry": return `Card charge retried on ${e.invoice}`;
      case "marketplace_disbursement": return `${e.marketplace} Marketplace payout ${e.payment_id}, ${A.moneyS(e.amount)}, for ${e.invoices.join(", ")}`;
      case "set_spend_alert": return Number(e.amount) ? `${c(e.customer)} set a spend alert at ${A.moneyS(e.amount)}` : `${c(e.customer)} turned spend alerts off`;
      case "change_payment_method": return `${c(e.customer)} now pays by ${e.to} from ${e.effective}`;
      case "register_capability": return `New feature to bill: ${e.capability}, metered in ${e.source_unit || e.billing_unit}`;
      case "set_capability_rating": return `${e.capability} priced at ${e.credits_per_unit ? e.credits_per_unit + " credits a unit" : e.price_ref}, rounded ${(e.conversion || {}).rounding || "to nearest"} ${((e.conversion || {}).granularity || "per_period").replace("_", " ")}`;
      case "add_billing_test": return `Billing test ${e.test_id} added for ${e.capability}`;
      case "revenue_signoff": return `Revenue sign-off on ${e.capability} by ${e.by}`;
      case "go_live": return `Go-live asked for: ${e.capability}`;
      case "release_draft": return `Released draft ${e.invoice}, ${e.by}: ${e.reason}`;
      case "correct_draft": return `Corrected draft ${e.invoice}, ${e.by} (${e.root_cause}): ${e.reason}`;
      case "void_draft": return `Voided draft ${e.invoice}, ${e.by}: ${e.reason}`;
      case "load_price": return `Price typed in for ${e.contract}-${e.line} from ${e.effective}, by ${e.by}`;
      case "top_up_credits": return `Credit top-up on ${e.contract}-${e.line}, ${A.moneyS(e.amount)}`;
      default: return e.type;
    }
  };

  // ---- before / after ----------------------------------------------------------------------------------
  const excKey = (r) => [r.date, r.kind, r.control, r.reference, r.detail].join("|");
  A.newExceptions = (before, after) => {
    const seen = new Map();
    for (const r of before) seen.set(excKey(r), (seen.get(excKey(r)) || 0) + 1);
    const out = [];
    for (const r of after) {
      const k = excKey(r);
      if (seen.get(k)) seen.set(k, seen.get(k) - 1); else out.push(r);
    }
    return out;
  };

  A.exceptionToast = (r) => {
    if (r.kind === "note") return { kind: "note", text: "Noted: " + r.detail.replace("(s)", "s") };
    if (r.kind === "flag") return { kind: "note", text: "Flagged for review: " + r.detail };
    return { kind: "caught", text: `${r.control} caught it: ${r.detail}` };
  };

  // What did a period close do? Derived from the journal and invoices that appeared.
  A.closeSummary = (before, after, month) => {
    const seenEntries = new Set(before.T.journal.map((j) => j.entry_id));
    const fresh = after.T.journal.filter((j) => !seenEntries.has(j.entry_id));
    const revenue = A.sum(fresh.filter((j) => /Revenue$/.test(j.account) && j.account !== "DeferredRevenue"), (j) => A.cents(j.credit) - A.cents(j.debit));
    const seenInv = new Set(before.T.invoices.map((i) => i.invoice));
    const usageInv = after.T.invoices.filter((i) => !seenInv.has(i.invoice) && i.source === "usage");
    const usageTotal = A.sum(usageInv, (i) => A.cents(i.amount));
    const had = new Set(A.drafts(before).map((r) => r.draft)), drafts = A.drafts(after).filter((r) => !had.has(r.draft));
    return { revenue, usageInvoices: usageInv, usageTotal, drafts, text: `${A.monthLabel(month)} closed. ${drafts.length ? `${drafts.length} usage invoice${drafts.length === 1 ? " is" : "s are"} waiting for review on the Bill run page. ` : ""}${usageInv.length ? `${usageInv.length} usage invoice${usageInv.length === 1 ? "" : "s"} issued (${A.money(usageTotal)}). ` : "No usage invoices to issue. "}${A.money(revenue)} of revenue recognized.` };
  };

  // Lineage of one invoice: journal entries that mention it, payments that name it, credits.
  A.lineage = (M, id) => {
    const groups = new Map();
    for (const j of M.T.journal) {
      if (j.source === id || j.memo.includes(id)) {
        if (!groups.has(j.entry_id)) groups.set(j.entry_id, { id: j.entry_id, date: j.date, memo: j.memo, lines: [] });
        groups.get(j.entry_id).lines.push(j);
      }
    }
    const entries = [...groups.values()];
    const payments = M.payments.filter((p) => (p.remittance || "").split(" ").includes(id)).map((p) => ({ ...p, how: "named on the remittance" }));
    for (const m of M.scenario.events.filter((e) => e.type === "match" && e.invoice === id)) {
      const p = M.payments.find((x) => x.payment_id === m.payment_id);
      if (p && !payments.some((x) => x.payment_id === p.payment_id)) payments.push({ ...p, how: "matched by an analyst" });
    }
    for (const r of M.ai.filter((x) => x.invoice === id && /applied/.test(x.outcome) && !/not applied|refused/.test(x.outcome))) {
      const p = M.payments.find((x) => x.payment_id === r.payment_id);
      if (p && !payments.some((x) => x.payment_id === p.payment_id)) payments.push({ ...p, how: r.gate_decision === "auto" ? "applied by the AI gate" : "AI match approved by " + r.reviewer });
    }
    const credits = entries.filter((e) => e.memo.startsWith("Credit memo"));
    return { entries, payments, credits };
  };

  A.reminderEmail = (M, inv, today) => {
    const c = M.custById[inv.customer];
    const dpd = A.dayDiff(inv.due_date, today);
    return [
      `To: Accounts payable, ${c ? c.name : inv.customer}`,
      `Subject: Invoice ${inv.invoice} is ${dpd > 0 ? dpd + " days past due" : "coming due"}`,
      "",
      `Hello,`,
      "",
      `Our records show invoice ${inv.invoice} for ${A.moneyS(inv.amount)}, dated ${A.longDate(inv.invoice_date)}, was due on ${A.longDate(inv.due_date)}. The open balance is ${A.moneyS(inv.open_ar || inv.open_deduction)}.`,
      "",
      `If it has already been paid, please send us the payment date and remittance details so we can apply it. If something is wrong with the invoice, reply and tell us what, and we will look into it right away.`,
      "",
      `Thank you,`,
      `Northbeam Data, Accounts Receivable`,
    ].join("\n");
  };

  if (typeof module !== "undefined" && module.exports) module.exports = A;
  root.LLActions = A;
})(typeof window !== "undefined" ? window : globalThis);
