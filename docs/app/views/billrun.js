// The bill run (DESIGN section 17) and launch readiness (section 16). Two pages under Usage.
// Checks, amounts, test results and refusals all come from the engine; the buttons append events.
(function () {
  "use strict";
  const LL = window.LL, A = LL.A, esc = LL.esc, U = LL.ui, C = LL.charts;
  LL.act = LL.act || {}; LL.forms = LL.forms || {};

  const CHECK = { "rate check": "Wrong price", duplicate: "Duplicate", "usage spike": "Usage spike", "out of band": "Unlike last month", "went quiet": "Went quiet", "incomplete usage": "Usage missing", "credit balance": "Credits ran out" };
  const HARD = ["rate check", "duplicate"];
  const num = (n) => Number(n).toLocaleString("en-US");
  const plural = (n, one, many) => `${num(n)} ${n === 1 ? one : many || one + "s"}`;
  const checksOf = (r) => r.checks.split("; ").filter(Boolean);
  // the engine writes plain numbers and ISO dates; show them the way the rest of the page does
  const plain = (t) => t.replace("reading(s)", "readings").replace(/([\d.]+) a unit|(\d{4}-\d{2}-\d{2})|(\d+\.\d{2})(?![\d%])|(\d{4,})(?![\d.])/g, (_, unit, date, money, n) => (unit ? `$${unit} a unit` : date ? A.longDate(date) : money ? A.moneyS(money) : num(n)));
  const cap = (t) => t.charAt(0).toUpperCase() + t.slice(1);
  const chips = (r) => checksOf(r).map((c) => U.badge(CHECK[c] || c, HARD.includes(c) ? "bad" : "attention")).join(" ");
  const section = (title, note, inner, flush) => `<section class="section"><div class="section__head"><h2 class="section__title">${esc(title)}</h2><span class="section__note">${esc(note)}</span></div><div class="surface${flush ? " surface--flush" : ""}">${inner}</div></section>`;
  const fold = (label, inner) => `<details class="an-detail"><summary>${esc(label)}</summary>${inner}</details>`;
  const plane = (label, main, note, act) => `<section class="today-plane" aria-label="${esc(label)}"><div class="today-plane__text"><span class="today-plane__label">${esc(label)}</span><span class="today-plane__date">${esc(main)}</span><span class="today-plane__note">${esc(note)}</span></div>${act || ""}</section>`;
  const controls = (M, ids) => section("What checks this", "Run on every replay.", U.table([
    { label: "Control", cls: "nowrap mono", html: (c) => esc(c.control_id) },
    { label: "What it does", html: (c) => esc(A.CONTROL_NAMES[c.control_id]) },
    { label: "Result", html: (c) => U.badge(c.result === "Pass" ? "Held" : "Failed", c.result === "Pass" ? "good" : "bad") },
    { label: "This run", cls: "wrap", html: (c) => `<span class="muted">${esc(c.note)}</span>` },
  ], M.controls.filter((c) => ids.includes(c.control_id)), {}), true);
  const who = { name: "by", label: "Your name or role", html: U.input("by", { value: "Billing manager" }) };
  const needName = (f, errs) => U.required(f, errs, "by", "Enter who is doing this.");
  const draftOf = (id) => A.drafts(LL.M).find((r) => r.draft === id);

  // ---- bill run: act on one draft ------------------------------------------------------------------
  LL.act.draftRelease = function (el) {
    const r = draftOf(el.dataset.id); if (!r) return;
    U.openDrawer({ crumbs: [["Bill run", "#/billing/run"], [r.draft]], title: "Release this invoice", render: () => `
      <p class="muted">${esc(LL.M.custName(r.customer))} will be billed ${A.moneyS(r.amount)} as it stands, dated today. The reason is kept with the invoice.</p>
      <p style="margin:var(--space-3) 0">${chips(r)}<small class="meter-detail">${esc(cap(plain(r.detail)))}.</small></p>
      <form data-form="draftRelease" data-id="${esc(r.draft)}" class="section" novalidate>
        ${U.field({ name: "reason", label: "Why is it right to send?", html: U.input("reason", { placeholder: "e.g. The customer confirmed the extra usage" }) })}${U.field(who)}
        <div class="form-actions"><button class="btn btn--primary" type="submit">Release invoice</button><button class="btn btn--secondary" type="button" data-act="closeDrawer">Cancel</button></div></form>` });
  };
  LL.forms.draftRelease = function (f) {
    const errs = {}; U.required(f, errs, "reason", "Enter a reason. A release without one is refused."); needName(f, errs);
    if (!U.showErrors(f, errs)) return;
    const id = f.dataset.id, r = draftOf(id), ev = A.ev.releaseDraft(LL.M.today, { invoice: id, by: U.val(f, "by"), reason: U.val(f, "reason") });
    U.closeDrawer();
    LL.commit({ events: [{ ev }], msg: (b, a) => (a.invById[id] ? `${id} released. ${a.custName(r.customer)} was billed ${A.moneyS(a.invById[id].amount)} today.` : null) });
  };

  LL.act.draftCorrect = function (el) {
    const r = draftOf(el.dataset.id); if (!r) return;
    const fix = A.draftFix(LL.M, r);
    const causes = ["Wrong price loaded", "Readings missing", "Service not registered", "Credits not entered", "Other"].map((x) => ({ v: x.toLowerCase(), l: x }));
    U.openDrawer({ crumbs: [["Bill run", "#/billing/run"], [r.draft]], title: "Correct this invoice", render: () => `
      <p>${chips(r)}<small class="meter-detail">${esc(cap(plain(r.detail)))}.</small></p>
      <div class="notice" style="margin-top:var(--space-4)">${fix.events.length ? `${esc(fix.text)} The invoice is then rebuilt and checked again.` : "There is no fix to suggest here. If the usage is right, release the invoice. If a price, plan or reading was wrong, fix that first; this rebuilds the invoice and checks it again."}</div>
      <form data-form="draftCorrect" data-id="${esc(r.draft)}" class="section" novalidate>
        ${U.field({ name: "root_cause", label: "What went wrong?", html: U.select("root_cause", causes, fix.cause || "other") })}
        ${U.field({ name: "reason", label: "What are you changing, and why?", html: U.input("reason", { value: fix.reason || "" }) })}${U.field(who)}
        <div class="form-actions"><button class="btn btn--primary" type="submit">${fix.events.length ? "Fix and rebuild" : "Rebuild"}</button><button class="btn btn--secondary" type="button" data-act="closeDrawer">Cancel</button></div></form>` });
  };
  LL.forms.draftCorrect = function (f) {
    const errs = {}; U.required(f, errs, "reason", "Say what changed. A correction without a reason is refused."); needName(f, errs);
    if (!U.showErrors(f, errs)) return;
    const id = f.dataset.id, r = draftOf(id), by = U.val(f, "by"), fix = A.draftFix(LL.M, r, by, LL.state.seq);
    const ev = A.ev.correctDraft(LL.M.today, { invoice: id, by, root_cause: U.val(f, "root_cause"), reason: U.val(f, "reason") });
    U.closeDrawer();
    LL.commit({
      events: fix.events.map((e) => ({ ev: e })).concat([{ ev }]),
      msg: (b, a) => {
        const now = a.T.prebill_review.find((x) => x.draft === id), inv = a.invById[id];
        if (now.status !== "corrected") return `${id} was rebuilt and is still held: ${plain(now.detail)}.`;
        return inv ? `${id} rebuilt, ${A.moneyS(r.amount)} to ${A.moneyS(inv.amount)}, and sent.` : `${id} rebuilt. Nothing is due.`;
      },
    });
  };

  // this month's charges against last month's, on one scale
  function compare(M, r) {
    const now = A.cents(r.charges), then = A.cents(r.prior_charges), max = Math.max(now, then, 1);
    const line = (label, v, cls) => `<div class="review__line"><span>${esc(label)}</span><span class="review__track"><i class="${cls}" style="width:${(v / max) * 100}%"></i></span><b>${A.money(v)}</b></div>`;
    return line(A.monthName(r.period.slice(0, 7)), now, "is-now") + (r.prior_charges ? line(A.monthName(A.shiftMonth(r.period.slice(0, 7), -1)), then, "") : `<p class="muted">No earlier month to compare.</p>`) + (A.cents(r.amount) !== now ? `<p class="review__due">${A.moneyS(r.amount)} due on this invoice after credits and earlier invoices.</p>` : "");
  }
  function card(M, r) {
    const hard = r.hard_stop === "yes", held = Number(r.days_held);
    return `<article class="review"><div class="review__why">
        <h3 class="review__name"><a class="row-link" href="#/customers/${esc(r.customer)}">${esc(M.custName(r.customer))}</a> <span class="mono review__id">${esc(r.draft)}</span></h3>
        <p>${chips(r)}</p><p class="muted">${esc(cap(plain(r.detail)))}.</p></div>
      <div class="review__cmp">${compare(M, r)}</div>
      <div class="review__act"><div class="btn-row">${hard ? "" : `<button class="btn btn--secondary btn--small" type="button" data-act="draftRelease" data-id="${esc(r.draft)}" aria-label="Release ${esc(r.draft)}">Release</button>`}<button class="btn ${hard ? "btn--primary" : "btn--secondary"} btn--small" type="button" data-act="draftCorrect" data-id="${esc(r.draft)}" aria-label="Correct ${esc(r.draft)}">Correct</button></div>
        <small class="meter-detail">${hard ? "Can't be released, only corrected. " : ""}Held ${plural(held, "day")}.</small></div></article>`;
  }

  // ---- billing quality tiles -------------------------------------------------------------------------
  const TILES = [
    ["first_time_right_pct", "Right the first time", "%", "Invoices never credited for our mistake"],
    ["billing_accuracy_pct", "Billing accuracy", "%", "Dollars billed that stayed billed"],
    ["metering_reliability_pct", "Metering reliability", "%", "Readings that reached their own month's bill run"],
    ["time_to_monetize_days", "Time to first invoice", " days", "From asking for a new feature to billing it"],
  ];
  function tiles(M) {
    return `<div class="grid">${TILES.map(([key, label, unit, note]) => {
      const rows = (M.T.billing_quality || []).filter((r) => r[key] !== ""), last = rows[rows.length - 1], prev = rows[rows.length - 2];
      const f = (v) => (unit === "%" ? v.toFixed(1) + "%" : Math.round(v) + unit);
      if (!last) return `<div class="col-3">${C.ban({ label, value: "n/a", cmp: { text: "Nothing to measure yet" } })}</div>`;
      const now = Number(last[key]), then = prev && Number(prev[key]), m = A.monthName(last.period), better = unit === "%" ? now >= then : now <= then;
      const diff = prev ? Math.abs(now - then) : 0;
      const cmp = !prev ? { text: `${m}. No earlier launch to compare` } : diff < 0.05 ? { text: `${m}. No change vs ${A.monthName(prev.period)}` } : { text: `${m}. ${now > then ? "▲" : "▼"} ${unit === "%" ? diff.toFixed(1) + " points" : Math.round(diff) + " days"} vs ${A.monthName(prev.period)}`, bad: !better };
      const ser = rows.map((r) => ({ d: A.monthEnd(r.period), v: Number(r[key]) }));
      return `<div class="col-3">${C.ban({ label, value: f(now), cmp, spark: (ser.length > 1 ? C.spark(ser, { name: label, fmt: f, bad: !better }) : "") + `<span class="kpi__note">${esc(note)}</span>` }).replace('class="kpi', 'class="kpi kpi--secondary')}</div>`;
    }).join("")}</div>`;
  }

  LL.billRunPage = function (M) {
    const open = A.drafts(M), all = M.T.prebill_review || [];
    const worst = open.slice().sort((a, b) => (a.hard_stop === b.hard_stop ? A.cents(b.amount) - A.cents(a.amount) : a.hard_stop === "yes" ? -1 : 1));
    const clean = all.filter((r) => r.status === "issued clean"), done = all.filter((r) => r.checks && r.status !== "in review" && r.status !== "issued clean").reverse();
    const next = M.nextToClose, lastRun = [...M.closedMonths].sort().pop();
    const run = lastRun ? all.filter((r) => r.period.slice(0, 7) === lastRun) : [];
    const sent = run.filter((r) => r.status === "issued clean").length;
    const head = plane(open.length ? "Waiting for you" : "Bill run", open.length ? `${plural(open.length, "invoice")}, ${A.money(A.sum(open, (r) => A.cents(r.amount)))}` : "Nothing is held", lastRun ? `${A.monthName(lastRun)}'s run made ${plural(run.length, "usage invoice")}. ${sent} passed every check and went out. ${next && next.status !== "closed" ? `The next run is when ${A.monthName(next.month)} closes.` : ""}` : "The first run is at month end.");
    const queue = open.length ? section("To review", "None of these has reached a customer. Revenue is already booked; only the invoice waits.", worst.map((r) => card(M, r)).join(""), true)
      : section("To review", "", U.empty("Nothing to review", "Every usage invoice passed its checks or was cleared. Undo or reset the demo to bring the examples back."), true);
    const quality = `<section class="section"><div class="section__head"><h2 class="section__title">How good is the billing?</h2><span class="section__note">By the month billed for. A late credit marks down the month that caused it.</span></div>${tiles(M)}</section>`;
    const history = done.length ? section("Reviewed", `${done.length} released, corrected or voided. ${clean.length} went out clean.`, U.table([
      { label: "Invoice", cls: "nowrap mono", html: (r) => esc(r.draft) },
      { label: "Customer", html: (r) => `<a class="row-link" href="#/customers/${esc(r.customer)}">${esc(M.custName(r.customer))}</a>` },
      { label: "Held for", html: chips },
      { label: "Drafted", num: true, html: (r) => A.moneyS(r.drafted_amount) },
      { label: "Sent", num: true, html: (r) => (r.status === "voided" ? "" : A.moneyS(r.amount)) },
      { label: "Outcome", cls: "wrap", html: (r) => `${esc(cap(r.status))} by ${esc(r.by)}, ${plural(Number(r.days_held), "day")}<small class="meter-detail">${esc(r.root_cause ? cap(r.root_cause) + ". " : "")}${esc(r.reason)}</small>` },
    ], done, {}), true) : "";
    const months = section("Every month", "The numbers behind the tiles.", U.table([
      { label: "Month", cls: "nowrap", html: (r) => esc(A.monthLabel(r.period)) },
      { label: "Invoices", num: true, html: (r) => esc(r.invoices_issued) },
      { label: "Billed", num: true, html: (r) => A.moneyS(r.billed) },
      { label: "Credited for errors", num: true, html: (r) => A.moneyS(r.billing_error_credits) },
      { label: "Right first time", num: true, html: (r) => (r.first_time_right_pct ? r.first_time_right_pct + "%" : "") },
      { label: "Readings on time", num: true, html: (r) => `${num(r.readings_billed_on_time)} of ${num(r.readings)}` },
      { label: "Held for review", num: true, html: (r) => `${r.drafts_flagged} of ${r.drafts}` },
    ], (M.T.billing_quality || []).slice().reverse(), {}), true);
    return { title: "Bill run", eyebrow: "Checked before it's sent", work: true, sub: "At month end every usage invoice starts as a draft. Clean ones go out. Anything odd waits here until a person clears it.", body: head + queue + quality + fold("History, monthly numbers and controls", history + months + controls(M, ["C-48", "C-49"])) };
  };

  // ---- launch readiness --------------------------------------------------------------------------------
  const ROUND = [["per_reading|up", "Round up every reading"], ["per_day|up", "Round up each day's total"], ["per_period|up", "Round up the invoice total"], ["per_period|nearest", "Round the invoice total to the nearest unit"]];
  const stepsOf = (c) => {
    const tested = c.tests_total !== "0" && c.tests_passed === c.tests_total;
    return [["Priced", c.state !== "requested"], [`${c.tests_passed} of ${c.tests_total} tests pass`, tested], ["Revenue sign-off", c.signed_off_by !== ""], ["Live", c.state === "live"]];
  };
  const READY = { red: ["Not ready", "bad"], yellow: ["Ready to go live", "attention"], green: ["Live", "good"] };
  const capOf = (name) => (LL.M.T.capabilities || []).find((c) => c.capability === name);
  const waiting = (c) => (c.held_quantity !== "0" ? `${num(c.held_quantity)} ${c.held_unit} held${c.held_value ? `, worth ${A.moneyS(c.held_value)}` : ""}` : "");

  LL.act.launchKit = function (el) {
    const name = el.dataset.cap; if (!capOf(name)) return;
    U.openDrawer({ crumbs: [["Launch readiness", "#/billing/launch"], [name]], title: name, refresh: true, render: () => kit(LL.M, name) });
  };
  function kit(M, name) {
    const c = capOf(name); if (!c) return U.empty("This feature is gone", "It was removed by an undo or a reset.");
    const live = c.state === "live", n = esc(name), rating = A.ratingOf(M, name);
    const tests = M.T.billing_tests.filter((t) => t.capability === name);
    const blockers = c.blockers.split("; ").filter(Boolean).filter((b) => b !== "no revenue sign-off" || c.state !== "requested");
    const step = (i, title, ok, inner) => `<section class="kit__step"><h3 class="kit__title">${i}. ${esc(title)} ${ok ? U.badge("Done", "good") : U.badge("To do")}</h3>${inner}</section>`;
    const cur = rating ? `${rating.conversion.granularity}|${rating.conversion.rounding}` : "";
    const s = stepsOf(c);
    const price = step(1, "Price and rounding", s[0][1], rating ? `<p>${esc(cap(c.price))}. ${esc(cap(c.conversion))}.</p>${live ? "" : `<form data-form="launchRating" data-cap="${n}" class="kit__form" novalidate>${U.field({ name: "rounding", label: "Rounding rule", hint: "Changing it reruns every test and clears the sign-off.", html: U.select("rounding", ROUND.map(([v, l]) => ({ v, l })), cur) })}<button class="btn btn--secondary btn--small" type="submit">Change rounding</button></form>`}` : `<p class="muted">No price yet.</p>`);
    const fact = (t) => `<li><b>${esc(t.test_id)}</b> ${U.badge(t.result === "pass" ? "Passes" : "Fails", t.result === "pass" ? "good" : "bad")}<small class="meter-detail">${plural(Number(t.readings), "reading")}. Should bill ${num(t.expected_quantity)} for ${A.moneyS(t.expected_amount)}. Bills ${num(t.actual_quantity)} for ${A.moneyS(t.actual_amount)}.</small></li>`;
    const test = step(2, "Billing tests", s[1][1], `${tests.length ? `<ul class="kit__tests">${tests.map(fact).join("")}</ul>` : `<p class="muted">No tests yet. Work out one bill by hand and enter it here.</p>`}${live ? "" : `<details class="kit__more"><summary>Add a test</summary><form data-form="launchTest" data-cap="${n}" class="kit__form" novalidate>
        ${U.field({ name: "readings", label: `Readings, in ${esc(c.held_unit || "units")}`, hint: "Separate them with spaces.", html: U.input("readings", { placeholder: "e.g. 1500 2500", inputmode: "numeric" }) })}
        ${U.field({ name: "quantity", label: "Units that should be billed", html: U.input("quantity", { inputmode: "numeric" }) })}
        ${U.field({ name: "amount", label: "Amount ($)", html: U.input("amount", { inputmode: "decimal" }) })}
        <button class="btn btn--secondary btn--small" type="submit">Add test</button></form></details>`}`);
    const sign = step(3, "Revenue sign-off", s[2][1], s[2][1] ? `<p>Signed off by ${esc(c.signed_off_by)}.</p>` : `<form data-form="launchSign" data-cap="${n}" class="kit__form" novalidate>${U.field({ name: "by", label: "Signed off by", html: U.input("by", { value: "Revenue accountant" }) })}${U.field({ name: "note", label: "How the revenue is recognized", html: U.input("note", { value: "Usage-based, recognized as consumed" }) })}<button class="btn btn--secondary btn--small" type="submit" ${rating ? "" : "disabled"}>Sign off</button></form>`);
    const go = step(4, "Go live", live, live ? `<p>Live since ${A.longDate(c.live_on)}.${c.first_billed ? ` First invoiced ${A.longDate(c.first_billed)}, ${c.time_to_monetize_days} days after it was asked for.` : " First invoice at the next month end."}</p>`
      : `${blockers.length ? `<p>Go-live will be refused:</p><ul class="kit__why">${blockers.map((b) => `<li>${esc(cap(plain(b)))}</li>`).join("")}</ul>` : `<p>Everything has passed. ${waiting(c) ? `Going live releases ${esc(waiting(c).replace(" held", ""))}.` : ""}</p>`}<button class="btn ${blockers.length ? "btn--secondary" : "btn--primary"}" type="button" data-act="launchGo" data-cap="${n}">Go live</button>`);
    return `<p class="muted">${esc(c.owner)} asked for this on ${A.longDate(c.requested_on)}.${waiting(c) ? ` ${esc(cap(waiting(c)))} until it goes live.` : ""}</p>${price}${test}${sign}${go}`;
  }
  LL.act.launchGo = function (el) {
    const name = el.dataset.cap, was = capOf(name);
    LL.commit({ events: [{ ev: A.ev.goLive(LL.M.today, { capability: name }) }], msg: (b, a) => { const c = a.T.capabilities.find((x) => x.capability === name); return c.state === "live" && was.state !== "live" ? `${name} is live.${was.held_quantity !== "0" ? ` ${num(was.held_quantity)} held ${was.held_unit} released to the next bill run.` : ""}` : null; } });
  };
  LL.forms.launchRating = function (f) {
    const name = f.dataset.cap, [granularity, rounding] = U.val(f, "rounding").split("|"), r = A.ratingOf(LL.M, name);
    const ev = A.ev.capabilityRating(LL.M.today, Object.assign({}, r, { conversion: Object.assign({}, r.conversion, { granularity, rounding }) }));
    LL.commit({ events: [{ ev }], msg: (b, a) => { const c = a.T.capabilities.find((x) => x.capability === name); return `Rounding changed. ${c.tests_passed} of ${c.tests_total} tests pass.`; } });
  };
  LL.forms.launchTest = function (f) {
    const errs = {}, raw = U.val(f, "readings").split(/[\s;]+/).filter(Boolean).map((x) => x.replace(/,/g, "")), whole = (x) => /^\d{1,12}$/.test(x);
    if (!raw.length || !raw.every(whole)) errs.readings = "Enter whole numbers separated by spaces, for example 1500 2500.";
    const q = U.val(f, "quantity").replace(/,/g, ""), amt = A.parseMoney(U.val(f, "amount"));
    if (!whole(q)) errs.quantity = "Enter a whole number of billed units.";
    if (!amt.ok) errs.amount = amt.msg;
    if (!U.showErrors(f, errs)) return;
    const id = `T-${LL.state.seq + 1}`, name = f.dataset.cap;
    LL.commit({ events: [{ ev: A.ev.billingTest(LL.M.today, { test_id: id, capability: name, readings: raw.map(Number), quantity: Number(q), amount: amt.value }) }], msg: (b, a) => { const t = a.T.billing_tests.find((x) => x.test_id === id); return `Test ${id} ${t.result === "pass" ? "passes" : `fails: it bills ${num(t.actual_quantity)} for ${A.moneyS(t.actual_amount)}`}.`; } });
  };
  LL.forms.launchSign = function (f) {
    const errs = {}; U.required(f, errs, "by", "Enter who signed off.");
    if (!U.showErrors(f, errs)) return;
    const name = f.dataset.cap;
    LL.commit({ events: [{ ev: A.ev.revenueSignoff(LL.M.today, { capability: name, by: U.val(f, "by"), note: U.val(f, "note") }) }], msg: () => `Revenue signed off on ${name}.` });
  };

  LL.launchPage = function (M) {
    const caps = (M.T.capabilities || []).slice().sort((a, b) => (a.state === "live") - (b.state === "live"));
    const notLive = caps.filter((c) => c.state !== "live"), worth = A.sum(notLive, (c) => A.cents(c.held_value));
    const head = plane("Waiting to launch", notLive.length ? (worth ? `${A.money(worth)} of usage` : plural(notLive.length, "feature")) : "Nothing", notLive.length ? "Customers are already using it. The usage is held, not lost, and bills once the feature goes live." : "Every feature that is being used is being billed.");
    const row = (c) => {
      const [label, kind] = READY[c.readiness] || [c.readiness, ""];
      return `<article class="launch"><div class="launch__name"><h3 class="review__name">${esc(c.capability)}</h3><p>${U.badge(label, kind)}</p></div>
        <ol class="launch__steps">${stepsOf(c).map(([t, ok]) => `<li class="${ok ? "is-done" : ""}"><span>${esc(t)}<span class="sr-only">${ok ? ", done" : ", not done"}</span></span></li>`).join("")}</ol>
        <div class="launch__fact"><span>${c.state === "live" ? (c.time_to_monetize_days ? `<b>${esc(c.time_to_monetize_days)} days</b> from request to first invoice` : "First invoice at the next month end") : `<b>${A.dayDiff(c.requested_on, M.today)} days</b> since it was asked for`}</span>${waiting(c) ? `<span>${esc(waiting(c))}</span>` : c.revenue !== "0.00" ? `<span>${A.moneyS(c.revenue)} earned so far</span>` : ""}</div>
        <div class="review__act"><button class="btn ${c.state === "live" ? "btn--secondary" : "btn--primary"} btn--small" type="button" data-act="launchKit" data-cap="${esc(c.capability)}" aria-label="Open the launch kit for ${esc(c.capability)}">${c.state === "live" ? "See launch kit" : "Open launch kit"}</button></div></article>`;
    };
    const list = section("New things to bill", "Priced, tested, signed off, then live. In that order, every time.", caps.length ? caps.map(row).join("") : U.empty("Nothing to launch", "New billable features show up here."), true);
    const rounding = section("Rounding, checked", "What converting units added to each invoice. The limit is one billing unit (C-47).", U.table([
      { label: "Invoice", cls: "nowrap mono", html: (r) => esc(r.invoice) },
      { label: "Feature", html: (r) => esc(r.capability) },
      { label: "Exact units", num: true, html: (r) => Number(r.exact_quantity).toLocaleString("en-US", { maximumFractionDigits: 2 }) },
      { label: "Billed units", num: true, html: (r) => num(r.billed_quantity) },
      { label: "Difference", num: true, html: (r) => A.moneyS(r.residual_value) },
      { label: "Result", html: (r) => U.badge(r.within_tolerance === "yes" ? "Within limit" : "Over limit", r.within_tolerance === "yes" ? "good" : "bad") },
    ], M.T.conversion_residuals || [], { emptyTitle: "No converted usage billed yet", emptyBody: "" }), true);
    const margin = section("Does it make money?", "Cost to serve is illustrative.", U.table([
      { label: "Feature", html: (r) => esc(r.capability) }, { label: "Month", cls: "nowrap", html: (r) => esc(A.monthLabel(r.period)) },
      { label: "Revenue", num: true, html: (r) => A.moneyS(r.revenue) }, { label: "Cost to serve", num: true, html: (r) => A.moneyS(r.illustrative_cost) },
      { label: "Margin", num: true, html: (r) => A.moneyS(r.illustrative_margin) }, { label: "Margin (%)", num: true, html: (r) => (r.illustrative_margin_pct ? r.illustrative_margin_pct + "%" : "") },
    ], M.T.capability_margin || [], { emptyTitle: "Nothing billed yet", emptyBody: "" }), true);
    return { title: "Launch readiness", eyebrow: "New features to bill", work: true, sub: "A new feature can't bill until it's priced, tested and signed off. Until then its usage is held.", body: head + list + fold("Rounding, margin and controls", rounding + margin + controls(M, ["C-46", "C-47"])) };
  };
})();
