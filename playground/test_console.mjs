// Smoke test for the operator console (docs/app). Loads the same wasm, data.js and actions.js the
// browser uses, replays the demo company, then appends the same events each UI action appends.
// Run: node playground/test_console.mjs   (after playground/build.sh)
import fs from "node:fs";
import vm from "node:vm";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const docs = path.join(here, "..", "docs");
const ctx = { window: {}, console, TextEncoder, TextDecoder };
ctx.globalThis = ctx; vm.createContext(ctx);
vm.runInContext(fs.readFileSync(path.join(docs, "playground", "data.js"), "utf8"), ctx);
vm.runInContext(fs.readFileSync(path.join(docs, "app", "actions.js"), "utf8"), ctx);
const D = ctx.window.LEDGERLINE_DATA, A = ctx.window.LLActions;
const { instance } = await WebAssembly.instantiate(fs.readFileSync(path.join(docs, "playground", "ledgerline.wasm")), {});
const run = A.runner(instance.exports, D.policy);

let passed = 0, failed = 0;
const check = (name, cond, extra) => { if (cond) { passed++; console.log("  ok   " + name); } else { failed++; console.log("  FAIL " + name + (extra ? "  -> " + extra : "")); } };

// The seed is stable from the 1st of the open month; run the baseline at mid-month, like a real visit.
const TODAY = A.addDays(D.company.as_of, 13);
function play(label, events, today = TODAY) {
  const user = events.map((ev) => ({ ev }));
  const sc = A.buildScenario(D.company, user, today);
  const out = run(sc, today);
  console.log(label);
  check("engine ok", out.ok, out.error);
  if (!out.ok) return null;
  check("0 controls failed", out.summary.controls_failed === 0, String(out.summary.controls_failed));
  check("trial balance ties", out.summary.tb_ties === true);
  return { out, M: A.model(out, sc, today) };
}
const caught = (r, control) => r.M.caught.filter((e) => e.control === control);
// The baseline catches: one C-01 credit hold (K8) and one C-13 per suggestion the gate routed to review.
// History has a few routed suggestions that people already decided; nothing else may be caught.
// seeded catches: the K8 credit hold (C-01), one C-13 route per AI review, and Kestrel's short AWS payout (C-38)
// plus one of each metering problem seeded for the Metering page: a replayed reading (C-04), usage missing
// against the product's total (C-42), a service with no contract (C-43), a rejected marketplace record (C-45)
// from the launch kit: one held-usage entry per new feature (C-46), and from the bill run: one draft
// already released and three waiting (C-48), and last autumn's credit for our own mistake (C-49)
const SEEDED = { "C-01": 1, "C-38": 1, "C-04": 1, "C-42": 1, "C-43": 1, "C-45": 1, "C-46": 2, "C-48": 4, "C-49": 1 };
const SEEDS = Object.values(SEEDED).reduce((a, b) => a + b, 0);
const onlyBaselineCatches = (M) => M.caught.length === SEEDS + M.ai.filter((r) => r.gate_decision === "review").length &&
  Object.entries(SEEDED).every(([c, n]) => M.caught.filter((e) => e.control === c).length === n) &&
  M.caught.filter((e) => e.control === "C-13").length === M.caught.length - SEEDS;

// ---- baseline: the seeded company ----
const base = play("Baseline: Northbeam Data on " + TODAY, []);
{
  const { M, out } = base;
  check("30 controls, all held", out.summary.controls_total === 30 && out.summary.controls_failed === 0);
  check("a year of history: 12 closed months (Mar 2025 to Feb 2026), March 2026 open", M.months.length === 13 && M.months[0].month === "2025-03" && M.months.slice(0, 12).every((m) => m.status === "closed") && M.months[12].status === "open", M.months.map((m) => m.status).join());
  check("an invoice is more than 30 days past due", M.pastDue.some((r) => Number(r.days_past_due) > 30), JSON.stringify(M.pastDue.map((r) => r.days_past_due)));
  check("a short-pay with a reason sits in deductions", M.T.invoices.some((i) => A.cents(i.open_deduction) > 0) && M.T.exceptions.some((e) => /short-pay/.test(e.detail) && /Credit for the Feb 12 outage/.test(e.detail)));
  check("an unapplied payment with no remittance", M.unappliedPayments.some((p) => p.remittance === "" && p.status === "unapplied"));
  check("an AI suggestion is pending review", M.aiPending.length === 1 && M.aiPending[0].gate_decision === "review", String(M.aiPending.length));
  check("an AI suggestion was auto-applied", M.ai.some((r) => r.gate_decision === "auto"));
  check("a contract is on credit hold (C-01 caught it)", M.holds.length === 1 && caught(base, "C-01").length === 1);
  check("a Feb usage invoice is open and current", M.aging.some((r) => r.invoice.endsWith("-2026-02") && r.bucket === "Current" && r.invoice.startsWith("K3")));
  check("invoiced customers use net 30; the marketplace customer net 35", D.company.customers.every((c) => c.terms === (c.payment_method === "marketplace" ? "net 35" : "net 30")));
  check("DSO from the invoices table matches the engine's own DSO", Math.abs(M.dso - Number(out.summary.dso)) < 0.051, `${M.dso} vs ${out.summary.dso}`);
  check("open AR equals the ledger's AccountsReceivable", M.openAR === M.gl("AccountsReceivable"), `${M.openAR} vs ${M.gl("AccountsReceivable")}`);
  check("unapplied cash equals the ledger's UnappliedCash", M.unapplied === -M.gl("UnappliedCash"));
  check("bad inputs caught = one of each seeded problem, and one C-13 route per AI review", onlyBaselineCatches(M), M.caught.map((e) => e.control).join());
  check("payments table has a row for every payment", M.payments.length === D.company.events.filter((e) => e.type === "payment").length, String(M.payments.length));
  check("contracts table has a row for every contract (15)", M.T.contracts.length === 15 && D.company.contracts.length === 15);
  check("usage billing: a threshold invoice, a failed charge collected on retry, a trial and a plan change", ["threshold invoice", "charge failed", "card charged on retry", "plan change"].every((x) => M.T.billing_events.some((e) => e.event === x)) && M.T.promo_ledger.length > 0);
  check("history: every AI review decision was made by a named reviewer", M.ai.filter((r) => r.gate_decision === "review").every((r) => /pending/.test(r.outcome) || r.reviewer !== ""));
}

// ---- record a payment ----
{
  const r = play("Record a payment (P-1012, no remittance)", [A.ev.payment(TODAY, { payment_id: "P-1012", customer: "CU-01", amount: "5000.00", remittance: [] })]);
  const p = r.M.payments.find((x) => x.payment_id === "P-1012");
  check("payment is unapplied", p && p.status === "unapplied" && p.unapplied === "5000.00");
  check("no new control exception", r.M.caught.length === base.M.caught.length);
}
{
  const r = play("Record a payment against an invoice (K4-L1-2026-02, 14,000)", [A.ev.payment(TODAY, { payment_id: "P-1012", customer: "CU-04", amount: "14000.00", remittance: ["K4-L1-2026-02"] })]);
  check("invoice is paid", A.cents(r.M.invById["K4-L1-2026-02"].open_ar) === 0);
}
{
  const r = play("Short-pay with a reason", [A.ev.payment(TODAY, { payment_id: "P-1012", customer: "CU-04", amount: "13000.00", remittance: ["K4-L1-2026-02"], reason: "Disputed rate" })]);
  check("1,000 moved to deductions", A.cents(r.M.invById["K4-L1-2026-02"].open_deduction) === 100000);
}
{
  const r = play("Duplicate payment ID (P-1008 again)", [A.ev.payment(TODAY, { payment_id: "P-1008", customer: "CU-04", amount: "12000.00", remittance: [] })]);
  check("C-05 caught the duplicate", caught(r, "C-05").length === 1);
  check("cash not double-counted", r.M.payments.filter((p) => p.payment_id === "P-1008" && p.status === "rejected-duplicate").length === 1);
  const t = A.exceptionToast(A.newExceptions(base.M.T.exceptions, r.M.T.exceptions)[0]);
  check("toast says what was caught", /^C-05 caught it:/.test(t.text), t.text);
}

// ---- match ----
{
  const r = play("Match P-1010 to K4-L1-2026-02", [A.ev.match(TODAY, { payment_id: "P-1010", invoice: "K4-L1-2026-02" })]);
  check("unapplied cash cleared", r.M.unappliedPayments.every((p) => p.payment_id !== "P-1010"));
  check("invoice paid", A.cents(r.M.invById["K4-L1-2026-02"].open_ar) === 0);
}

// ---- AI review ----
{
  const r = play("Review: approve P-1011", [A.ev.review(TODAY, { payment_id: "P-1011", invoice: "K2-L1-2026-03", decision: "approve", reviewer: "Pat Morgan" })]);
  check("queue empty and invoice applied", r.M.aiPending.length === 0 && A.cents(r.M.invById["K2-L1-2026-03"].open_ar) === 0);
}
{
  const r = play("Review: reject P-1011", [A.ev.review(TODAY, { payment_id: "P-1011", invoice: "K2-L1-2026-03", decision: "reject", reviewer: "Pat Morgan" })]);
  check("cash stays unapplied", r.M.unappliedPayments.some((p) => p.payment_id === "P-1011") && r.M.aiPending.length === 0);
}
{
  const r = play("Review by the policy author", [A.ev.review(TODAY, { payment_id: "P-1011", invoice: "K2-L1-2026-03", decision: "approve", reviewer: "FP&A analyst (synthetic)" })]);
  check("C-17 refused it, still pending", caught(r, "C-17").length === 1 && r.M.aiPending.length === 1);
}

// ---- usage ----
const u1 = A.ev.usage(TODAY, { event_id: "UI-0001", contract: "K3", metric: "api_calls", quantity: 100000 });
{
  const r = play("Record usage", [u1]);
  check("no exception", r.M.caught.length === base.M.caught.length);
}
{
  const r = play("Send the same usage event again", [u1, JSON.parse(JSON.stringify(u1))]);
  check("C-04 ignored the duplicate", caught(r, "C-04").length === caught(base, "C-04").length + 1);
}
{
  const r = play("Usage dated in a closed month (end of February)", [A.ev.usage("2026-02-28", { event_id: "UI-0002", contract: "K3", metric: "api_calls", quantity: 5000 })]);
  check("C-07 caught the cutoff", caught(r, "C-07").length === 1);
}

// ---- disputes and write-offs ----
{
  const r = play("Open a dispute on K7-L2-2026-01", [A.ev.dispute(TODAY, { invoice: "K7-L2-2026-01", reason: "Pricing differs from the quote" })]);
  check("invoice shows as disputed", r.M.aging.find((a) => a.invoice === "K7-L2-2026-01").disputed === "true");
}
{
  const r = play("Resolve a dispute as a credit of 2,000", [
    A.ev.dispute(TODAY, { invoice: "K7-L2-2026-01", reason: "Pricing differs from the quote" }),
    A.ev.resolve(TODAY, { invoice: "K7-L2-2026-01", outcome: "credit", amount: "2000.00" })]);
  check("2,000 credited", A.cents(r.M.invById["K7-L2-2026-01"].credited) === 200000);
}
{
  const r = play("Resolve the deduction as collect", [A.ev.resolve(TODAY, { invoice: "K2-L1-2026-02", outcome: "collect", amount: "" })]);
  check("deduction back in AR", A.cents(r.M.invById["K2-L1-2026-02"].open_ar) === 15000 && A.cents(r.M.invById["K2-L1-2026-02"].open_deduction) === 0);
}
{
  const r = play("Write-off, same person posts and approves", [A.ev.writeOff(TODAY, { invoice: "K7-L2-2026-01", amount: "12000.00", posted_by: "Sam", approved_by: "sam" })]);
  check("C-09 rejected it", caught(r, "C-09").length === 1);
  check("invoice still open", A.cents(r.M.invById["K7-L2-2026-01"].open_ar) === 1200000);
}
{
  const r = play("Write-off with two people", [A.ev.writeOff(TODAY, { invoice: "K7-L2-2026-01", amount: "12000.00", posted_by: "Sam", approved_by: "Robin" })]);
  check("written off", A.cents(r.M.invById["K7-L2-2026-01"].written_off) === 1200000 && caught(r, "C-09").length === 0);
}

// ---- credit hold release ----
{
  const r = play("Release the credit hold on K8", [A.ev.creditApprove(TODAY, { contract: "K8", approved_by: "Jordan Lee" })]);
  check("K8 active and invoiced", r.M.contractRows.K8.status === "active" && !!r.M.invById["K8-L1-2026-03"]);
}

// ---- time and close ----
{
  const r = play("Move today to month end (March 31)", [], "2026-03-31");
  const m = r.M.months.find((x) => x.month === "2026-03");
  check("March is ready to close", m.status === "ready");
}
{
  const before = play("Close March: before", [], "2026-03-31");
  const r = play("Close March", [A.ev.close("2026-03-31", { period: "2026-03" })], "2026-03-31");
  const s = A.closeSummary(before.M, r.M, "2026-03");
  console.log("  toast: " + s.text);
  check("usage invoices are issued or held for review", s.usageInvoices.length >= 1 && s.usageInvoices.length + s.drafts.length >= 3, `${s.usageInvoices.length} issued, ${s.drafts.length} held`);
  check("the close says how many are held", /waiting for review/.test(s.text), s.text);
  check("revenue recognized", s.revenue > 0);
  check("credits running out holds the overage invoice (K5-L2-2026-03)", s.drafts.some((d) => d.draft === "K5-L2-2026-03" && /credit balance/.test(d.checks)), s.drafts.map((d) => d.draft + " " + d.checks).join());
  const rel = play("Release the overage", [A.ev.close("2026-03-31", { period: "2026-03" }), A.ev.releaseDraft("2026-03-31", { invoice: "K5-L2-2026-03", by: "Billing manager", reason: "Customer expects the overage" })], "2026-03-31");
  check("prepaid-credit overage billed once released", !!rel.M.invById["K5-L2-2026-03"]);
  check("March closed", r.M.months.find((x) => x.month === "2026-03").status === "closed");
}
{
  const r = play("Month passes without a close (April 5)", [], "2026-04-05");
  check("March flagged as past its end and not closed", r.M.months.find((x) => x.month === "2026-03").pastEnd);
}


// ---- calendar shift: the browser slides the company to the visitor's current month ----
check("shiftDate keeps month-ends", A.shiftDate("2026-02-28", 1) === "2026-03-31" && A.shiftDate("2026-01-31", 1) === "2026-02-28");
check("shiftDate clamps days", A.shiftDate("2026-01-30", 1) === "2026-02-28" && A.shiftDate("2026-03-14", 9) === "2026-12-14");
const SAMPLES = [];
for (const n of [0, 1, 5, 9, 10, 21]) for (const k of [0, 7, 14, 21, 30]) SAMPLES.push([n, k]);
for (const [n, k] of SAMPLES) {
  // the browser pins today to the real date: the 1st of the open month, up to 30 days later
  const sc0 = A.shiftScenario(D.company, n), first = sc0.as_of, today = A.addDays(first, k);
  const lastSeed = sc0.events.map((e) => e.date).sort().pop();
  const sc = A.buildScenario(sc0, [], today);
  const out = run(sc, today);
  const tag = `shift +${n}m, today ${today} (day ${k})`;
  check(tag + ": every seeded event is on or before the 1st", lastSeed <= first, lastSeed);
  check(tag + ": engine ok", out.ok, out.error);
  if (!out.ok) continue;
  const M = A.model(out, sc, today), dso = Number(out.summary.dso);
  check(tag + ": 0 controls failed, TB ties", out.summary.controls_failed === 0 && out.summary.tb_ties);
  const old = M.pastDue.filter((r) => Number(r.days_past_due) > 30).length;
  check(tag + ": seeded state visible (2 unapplied, 1 pending AI, 1 auto AI, short-pay, K8 hold, aged invoice, open usage invoice)",
    M.unappliedPayments.length === 2 && M.unappliedPayments.some((p) => p.remittance === "") &&
    M.aiPending.length === 1 && Number(M.aiPending[0].confidence) < 0.9 &&
    M.ai.some((r) => r.gate_decision === "auto" && Number(r.confidence) >= 0.9) &&
    M.T.invoices.some((i) => A.cents(i.open_deduction) > 0) &&
    out.tables.contracts.rows.filter((r) => r[2] === "credit_hold").length === 1 &&
    (old >= 1 || (k < 3 && M.pastDue.some((r) => Number(r.days_past_due) >= 28))) &&
    A.cents((M.invById["K3-L1-" + A.shiftMonth("2026-02", n)] || {}).open_ar) > 0,
    `unapplied ${M.unappliedPayments.length}, pending ${M.aiPending.length}, pastDue>30 ${old}`);
  check(tag + ": DSO in [30, 55]", dso >= 30 && dso <= 55, String(dso));
  check(tag + ": no new bad inputs (only the seeded ones)", onlyBaselineCatches(M), String(M.caught.length));
}

// ---- a year of trends: replay every month-end, the way the Analytics charts do ----
{
  const first = D.company.events.map((e) => e.date).sort()[0];
  const ends = [];
  for (let m = A.monthOf(first); m <= "2026-02"; m = A.nextMonth(m)) ends.push(A.monthEnd(m));
  console.log("Trends: replay " + ends.length + " month-ends, " + ends[0] + " to " + ends[ends.length - 1]);
  const pts = [];
  let allOk = true, allHeld = true, allTie = true;
  for (const d of ends) {
    const sc = A.buildScenario(D.company, [], d), out = run(sc, d);
    if (!out.ok) { allOk = false; continue; }
    const M = A.model(out, sc, d);
    if (out.summary.controls_failed !== 0) allHeld = false;
    if (!out.summary.tb_ties) allTie = false;
    const over30 = M.pastDue.filter((r) => Number(r.days_past_due) > 30).length;
    pts.push({ d, dso: M.dso, over30 });
    console.log(`  ${d}  DSO ${M.dso}  invoices >30 days past due ${over30}  open AR ${A.money0(M.openAR)}`);
  }
  check("every month-end replay is ok", allOk && pts.length === ends.length, `${pts.length}/${ends.length}`);
  check("every month-end replay: 0 controls failed", allHeld);
  check("every month-end replay: trial balance ties", allTie);
  const dsos = pts.map((p) => p.dso);
  check("DSO varies over the year (max - min >= 8 days)", Math.max(...dsos) - Math.min(...dsos) >= 8, `${Math.min(...dsos)} to ${Math.max(...dsos)}`);
  check("invoices >30 days past due at 2 or more month-ends", pts.filter((p) => p.over30 > 0).length >= 2, pts.map((p) => p.over30).join());
  check("no invoice >30 days past due at 2 or more month-ends", pts.filter((p) => p.over30 === 0).length >= 2, pts.map((p) => p.over30).join());
  // revenue by month from the last replay's journal
  const dLast = ends[ends.length - 1], scL = A.buildScenario(D.company, [], dLast), ML = A.model(run(scL, dLast), scL, dLast);
  const byMonth = ends.map((d) => { const m = A.monthOf(d); return A.sum(Object.values(ML.revByStream), (s) => s[m] || 0); });
  const q = (i) => A.sum(byMonth.slice(i, i + 3), (x) => x);
  check("revenue grows: last quarter above first quarter", q(byMonth.length - 3) > q(0) && byMonth.every((x) => x > 0), byMonth.map((x) => Math.round(x / 100)).join());
  check("DSO has come back down from its peak by the last month-end (collections improved)", dsos[dsos.length - 1] < Math.max(...dsos) - 15, String(dsos[dsos.length - 1]));
}

// ---- customer billing page: the customer's own setting, and credit left from the engine ----
{
  const r = play("Customer page: Lumen lowers its spend alert to $500, then has a busy day", [
    { date: TODAY, type: "set_spend_alert", customer: "CU-11", amount: "500.00" },
    A.ev.usage(TODAY, { event_id: "PORTAL-T1", contract: "K15", metric: "compute_minutes", quantity: 100000 }),
  ]);
  if (r) {
    const spend = r.M.T.alerts.filter((a) => a.customer === "CU-11" && a.base === "500.00");
    check("new alert line fires its own levels (50/75/90/100 of $500)", spend.map((a) => a.percent).join() === "50,75,90,100", spend.map((a) => a.percent).join());
    check("setting is on the billing log", r.M.T.billing_events.some((e) => e.customer === "CU-11" && e.event === "spend alert set" && e.amount === "500.00"));
    check("usage was not capped by the alert", r.M.T.payg.find((x) => x.customer === "CU-11").uninvoiced === "550.00", r.M.T.payg.find((x) => x.customer === "CU-11").uninvoiced);
    const k14 = r.M.T.credit_pools.find((x) => x.contract === "K14");
    check("credit pools come from the engine: Kestrel's commitment is used up", k14 && k14.remaining === "0.00" && k14.funded === "24000.00");
    check("describeEvent names the setting", /spend alert at \$500\.00/.test(A.describeEvent({ type: "set_spend_alert", customer: "CU-11", amount: "500.00" }, r.M)));
  }
}

// ---- metering page: each fix button appends one event and clears its row ----
{
  const rowOf = (M, kind) => M.T.meter_exceptions.find((r) => r.kind === kind && !A.launchHold(r));
  const adds = (M) => { const by = {}; for (const r of M.T.meter_flow) (by[r.metric] = by[r.metric] || {})[r.stage] = Number(r.quantity); return Object.values(by).every((b) => b.received === b.duplicate + b.refused + b.held + b.invoiced + b.open); };
  const gap = rowOf(base.M, "gap"), held = rowOf(base.M, "held"), mkt = rowOf(base.M, "marketplace");
  check("metering: three problems open in the demo", [gap, held, mkt].every((r) => r && r.status === "open"), JSON.stringify(base.M.T.meter_exceptions));
  check("metering: the waterfall adds up for every meter", adds(base.M));
  check("metering: every reading has one row of lineage", base.M.T.meter_readings.length === D.company.events.filter((e) => (e.type === "usage" || e.type === "meter_read") && e.date <= TODAY).length);
  check("metering: missing usage is valued at the plan price", gap.value === (Number(gap.quantity) * 0.007).toFixed(2), gap.value);

  const g = play("Metering: request the missing usage", [A.ev.meterRead(TODAY, { event_id: "RE-1", service: gap.service, meter: gap.meter, quantity: Number(gap.quantity), used_on: gap.usage_date })]);
  check("the gap cleared and nothing new is held", rowOf(g.M, "gap").status === "cleared" && g.M.T.meter_exceptions.length === base.M.T.meter_exceptions.length);
  check("late usage went to the open month (C-07)", caught(g, "C-07").length === 1);

  const h = play("Metering: assign the stray service to Lumen", [A.ev.registerService(TODAY, { service: held.service, contract: "K15" })]);
  check("held readings are released", rowOf(h.M, "held").status === "cleared" && h.M.T.meter_readings.filter((r) => r.service === held.service).every((r) => r.contract === "K15" && r.stage === "open"));
  check("Lumen's uninvoiced usage rises by 36,000 x 0.0055 = 198.00", A.cents(h.M.T.payg.find((x) => x.customer === "CU-11").uninvoiced) - A.cents(base.M.T.payg.find((x) => x.customer === "CU-11").uninvoiced) === 19800);

  const m = play("Metering: fix and resend the marketplace record", [A.ev.meteringAccepted(TODAY, { contract: mkt.service, metric: mkt.meter, used_on: mkt.usage_date })]);
  check("the marketplace accepted it", rowOf(m.M, "marketplace").status === "cleared" && m.M.T.marketplace_metering.every((r) => r.status === "accepted"));
  check("all three describe themselves in the event log", ["meter_read", "register_service", "metering_accepted", "metering_rejected", "source_total"].every((t) => A.describeEvent({ type: t, quantity: 1, service: "s", contract: "K1", metric: "m", used_on: "2026-01-01" }, base.M) !== t));
}

// ---- bill run: each button's events, end to end ----
{
  const row = (M, id) => M.T.prebill_review.find((r) => r.draft === id), D0 = A.drafts(base.M);
  check("bill run: three drafts wait, one of them a hard stop", D0.length === 3 && D0.filter((r) => r.hard_stop === "yes").map((r) => r.draft).join() === "K14-L3-2026-02", D0.map((r) => r.draft + " " + r.checks).join(" | "));
  check("bill run: a draft is not an invoice yet", D0.every((r) => !base.M.invById[r.draft]));
  const id = "K13-L2-2026-02", why = { invoice: id, by: "Billing manager", reason: "First full month on the Scale plan" };
  const r = play("Bill run: release Harrow's invoice", [A.ev.releaseDraft(TODAY, why)]);
  check("it is billed today for the drafted amount", r.M.invById[id].amount === row(base.M, id).amount && r.M.invById[id].invoice_date === TODAY);
  check("the reason is kept", row(r.M, id).status === "released" && row(r.M, id).reason === why.reason);
  const revBefore = A.sum(Object.values(base.M.revByStream), (s) => A.sum(Object.values(s), (x) => x)), revAfter = A.sum(Object.values(r.M.revByStream), (s) => A.sum(Object.values(s), (x) => x));
  check("releasing does not change revenue", revBefore === revAfter, `${revBefore} vs ${revAfter}`);
  const no = play("Bill run: try to release the wrong price", [A.ev.releaseDraft(TODAY, { invoice: "K14-L3-2026-02", by: "Billing manager", reason: "Looks fine" })]);
  check("C-48 refused it", caught(no, "C-48").length === SEEDED["C-48"] + 1 && !no.M.invById["K14-L3-2026-02"]);
  for (const [d, amount] of [["K14-L3-2026-02", "240.00"], ["K14-L2-2026-02", "8092.00"]]) {
    const fix = A.draftFix(base.M, row(base.M, d), "Billing manager", 0);
    check(`${d}: there is a fix to suggest`, fix.events.length === 1 && fix.text !== "" && fix.cause !== "", JSON.stringify(fix));
    const c = play(`Bill run: correct ${d}`, [...fix.events, A.ev.correctDraft(TODAY, { invoice: d, by: "Billing manager", root_cause: fix.cause, reason: fix.reason })]);
    check(`${d} is rebuilt and sent at ${amount}`, row(c.M, d).status === "corrected" && (c.M.invById[d] || {}).amount === amount, JSON.stringify(row(c.M, d)));
  }
  const nofix = A.draftFix(base.M, row(base.M, id));
  check("a spike or a jump has no automatic fix", nofix.events.length === 0);
  const still = play("Bill run: rebuild without fixing anything", [A.ev.correctDraft(TODAY, { invoice: id, by: "Billing manager", root_cause: "other", reason: "Try again" })]);
  check("it is still held", row(still.M, id).status === "in review");
  const q = base.M.T.billing_quality;
  check("quality: one row per closed month", q.length === base.M.closedMonths.size);
  check("quality: the August mistake marks down August only", q.filter((x) => x.first_time_right_pct !== "100.0").map((x) => x.period).join() === "2025-08");
  check("quality: this year's launch took 54 days", q.filter((x) => x.time_to_monetize_days).map((x) => x.period + " " + x.time_to_monetize_days).join() === "2026-01 54.0");
}

// ---- play the month, from any day of it: a full month of usage, then the close ----
{
  const rates = A.playRates(D.company), ev = [];
  for (let d = "2026-03-01"; d <= "2026-03-31"; d = A.addDays(d, 1)) ev.push(...A.playDay(rates, d));
  check("play: every running usage meter takes part", ["K14|compute_minutes", "K15|compute_minutes", "copperline-prod|assistant", "dovetail-prod|vector"].every((k) => rates.some((r) => r.of + "|" + r.meter === k)), rates.map((r) => r.of + "|" + r.meter).join());
  const r = play("Play March and close it", [...ev, A.ev.close("2026-03-31", { period: "2026-03" })], "2026-03-31");
  const held = A.drafts(r.M).filter((x) => x.period.startsWith("2026-03"));
  console.log("  held: " + held.map((x) => `${x.draft} (${x.checks})`).join(", "));
  check("play: usage already sent for the month is not sent twice", !rates.some((r) => ["K3", "K4", "K5"].includes(r.of)));
  check("a normal month does not flood the review", held.length <= 3 && !held.some((x) => /went quiet/.test(x.checks)));
}

// ---- launch readiness: the whole kit, one button at a time ----
{
  const V = "Vector search", capOf = (r) => r.M.T.capabilities.find((c) => c.capability === V), c0 = capOf(base);
  check("launch: usage is held and valued, one test fails", c0.readiness === "red" && c0.held_quantity === "1038000" && c0.held_value === "417.60" && c0.tests_passed === "1" && c0.tests_total === "2", JSON.stringify(c0));
  const early = play("Launch: go live too soon", [A.ev.goLive(TODAY, { capability: V })]);
  check("C-46 refused it and said why", capOf(early).state === "priced" && caught(early, "C-46").some((e) => /go-live refused/.test(e.detail) && /VS-1/.test(e.detail) && /sign-off/.test(e.detail)));
  const rate = A.ratingOf(base.M, V), fixed = A.ev.capabilityRating(TODAY, { ...rate, conversion: { ...rate.conversion, granularity: "per_period" } });
  const sign = A.ev.revenueSignoff(TODAY, { capability: V, by: "Revenue accountant", note: "Usage-based" });
  const t = play("Launch: change the rounding and add a test", [fixed, A.ev.billingTest(TODAY, { test_id: "T-1", capability: V, readings: [1500, 2600], quantity: 5, amount: "2.00" })]);
  check("all three tests pass", capOf(t).tests_passed === "3" && capOf(t).tests_total === "3");
  check("held usage is worth less with fair rounding: (952 + 87) x 0.40, a month at a time", capOf(t).held_value === "415.60", capOf(t).held_value);
  const s = play("Launch: revenue signs off", [fixed, sign]);
  check("ready to go live", capOf(s).readiness === "yellow" && capOf(s).blockers === "");
  const g = play("Launch: go live", [fixed, sign, A.ev.goLive(TODAY, { capability: V })]);
  check("it is live and nothing is held", capOf(g).state === "live" && capOf(g).held_quantity === "0");
  const end = play("Launch: the first invoice", [fixed, sign, A.ev.goLive(TODAY, { capability: V }), A.ev.close("2026-03-31", { period: "2026-03" })], "2026-03-31");
  check("the held usage is on the March invoice", A.cents((end.M.invById["K4-L2-2026-03"] || {}).amount) === 41520, JSON.stringify(end.M.invById["K4-L2-2026-03"] || A.drafts(end.M).map((x) => x.draft)));
  check("every new event describes itself", ["register_capability", "set_capability_rating", "add_billing_test", "revenue_signoff", "go_live", "release_draft", "correct_draft", "void_draft", "load_price", "top_up_credits"].every((x) => A.describeEvent({ type: x, invoice: "I", contract: "K1", capability: "x", amount: "1.00" }, base.M) !== x));
}

// ---- usage trends: ties to the journal and the seed ----
{
  const u = A.usage(base.M), last = base.M.revByStream.UsageRevenue[u.last];
  check("usage: revenue ties to the journal", u.revenue === last && u.last === A.shiftMonth(A.monthOf(TODAY), -1), `${u.revenue} vs ${last}`);
  check("usage: every dollar has a customer and they sum to the total", u.customers.every((r) => base.M.custById[r.id]) && A.sum(u.customers, (r) => r.now) === u.revenue);
  check("usage: every month's customers sum to the journal", u.months.every((m, i) => A.sum(u.customers, (r) => r.series[i]) === (base.M.revByStream.UsageRevenue[m] || 0)));
  check("usage: Kestrel's compute volume matches its billed readings", u.volume.compute_minutes[u.last] === 1120000 + 1120000 + 164000, String(u.volume.compute_minutes[u.last]));
  check("usage: growth compares only customers billed in both months", u.same.length > 0 && u.same.every((c) => u.customers.find((r) => r.id === c).then > 0));
  check("usage: unpaid usage is the open metering value (252.00 + 1,960.00)", u.unbilled === 221200 && u.toWork === 3, String(u.unbilled));
}

// ---- money validation helper ----
check("parseMoney accepts $5,000.50", A.parseMoney("$5,000.50").value === "5000.50");
check("parseMoney rejects words", !A.parseMoney("abc").ok && !A.parseMoney("").ok && !A.parseMoney("0").ok);

console.log(`\n${passed} checks passed, ${failed} failed`);
process.exit(failed ? 1 : 0);
