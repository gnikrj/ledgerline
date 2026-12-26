// Metering: what happens to a reading between the product and the invoice (DESIGN section 15).
// The waterfall and the work list come straight from the engine tables; the buttons append events.
(function () {
  "use strict";
  const LL = window.LL, A = LL.A, esc = LL.esc, U = LL.ui;
  LL.act = LL.act || {}; LL.forms = LL.forms || {};

  const METER = { compute_minutes: ["Compute", "unit-minutes"], storage_gb: ["Storage", "GB, one reading a day"], api_calls: ["API calls", "calls"], assistant: ["AI assistant", "seconds"], ai_minutes: ["AI assistant", "seconds"], vector: ["Vector search", "searches"], vector_searches: ["Vector search", "searches"], records: ["Records", "records"], streams: ["Streams", "streams"], compute: ["Compute", "unit-minutes"] };
  const name = (m) => (METER[m] ? METER[m][0] : m.replace(/_/g, " "));
  const unit = (m) => (METER[m] ? METER[m][1] : "units");
  const STAGES = [
    ["duplicate", "Duplicates ignored", "Same event sent twice"],
    ["refused", "Refused", "Customer suspended or contract not active"],
    ["held", "Held", "No contract, no price, or not launched yet"],
    ["open", "Waiting for month end", "Booked, not invoiced yet"],
    ["invoiced", "Invoiced", "Billed or covered by credits"],
  ];
  LL.meterName = (m) => [name(m), m === "storage_gb" ? "GB a day, average" : unit(m)];
  const num = (n) => Number(n).toLocaleString("en-US");
  const prevMonth = (m) => { const [y, mo] = m.split("-").map(Number); return mo === 1 ? `${y - 1}-12` : `${y}-${String(mo - 1).padStart(2, "0")}`; };

  // Who a row belongs to. Usage totalled by contract carries the contract id as its service.
  LL.meterOwner = (M, r) => { const k = M.contractById[r.service]; return k ? k.customer : null; };
  const who = (M, r) => { const c = LL.meterOwner(M, r); return c ? `<a class="row-link" href="#/customers/${esc(c)}">${esc(M.custName(c))}</a>` : `<span class="mono">${esc(r.service)}</span>`; };
  const KIND = { gap: "Missing usage", held: "No contract or price", quiet: "Meter went quiet", marketplace: "Marketplace rejected it" };
  const CONTROL = { gap: "C-42", held: "C-43", quiet: "C-44", marketplace: "C-45" };
  LL.meterKind = KIND;

  // thousands separators for the engine's plain numbers, and "3 readings" for "3 reading(s)"
  const detail = (r) => { const t = r.detail.replace(/(\d+) reading\(s\)/, (_, n) => `${n} reading${n === "1" ? "" : "s"}`).replace(/(\d+) day\(s\)/, (_, n) => `${n} day${n === "1" ? "" : "s"}`).replace(/(^|\s)(\d{4,})(?=[,;\s]|$)/g, (_, a, n) => a + num(n)); return t.charAt(0).toUpperCase() + t.slice(1) + "."; };

  const rowKey = (r) => [r.kind, r.service, r.meter, r.usage_date].join("|");
  const find = (key) => (LL.M.T.meter_exceptions || []).find((r) => rowKey(r) === key);

  LL.act.meterRecover = function (el) {
    const r = find(el.dataset.key); if (!r) return;
    const id = `RE-${r.service}-${r.usage_date}-${LL.state.seq + 1}`;
    LL.commit({
      events: [{ ev: A.ev.meterRead(LL.M.today, { event_id: id, service: r.service, meter: r.meter, quantity: Number(r.quantity), used_on: r.usage_date }), label: `Recovered ${num(r.quantity)} ${unit(r.meter)} for ${r.usage_date}` }],
      msg: () => `The product sent the missing ${num(r.quantity)} ${unit(r.meter)}. The two totals agree again.`,
    });
  };
  LL.act.meterResend = function (el) {
    const r = find(el.dataset.key); if (!r) return;
    LL.commit({
      events: [{ ev: A.ev.meteringAccepted(LL.M.today, { contract: r.service, metric: r.meter, used_on: r.usage_date }), label: `Resent the ${r.usage_date} marketplace record for ${r.service}` }],
      msg: () => `Record corrected and accepted. The marketplace will bill ${A.moneyS(r.value)} for it.`,
    });
  };
  LL.act.meterView = function (el) { LL.filters[el.dataset.which] = el.dataset.value; LL.render(); };
  LL.forms.meterAssign = function (f) {
    const contract = f.elements.contract.value, service = f.dataset.service;
    if (!contract) { LL.toast("Choose the contract this service belongs to.", { kind: "note" }); f.elements.contract.focus(); return; }
    LL.commit({
      events: [{ ev: A.ev.registerService(LL.M.today, { service, contract }), label: `Registered ${service} to ${contract}` }],
      msg: (before, after) => {
        const n = (after.T.meter_readings || []).filter((r) => r.service === service && (r.stage === "open" || r.stage === "invoiced")).length;
        return `${service} now bills to ${after.custName(after.contractById[contract].customer)}. ${n} held reading${n === 1 ? "" : "s"} released.`;
      },
    });
  };

  function fix(M, r) {
    const key = esc(rowKey(r));
    if (r.kind === "gap" && Number(r.quantity) > 0) return `<button class="btn btn--secondary btn--small" type="button" data-act="meterRecover" data-key="${key}">Request missing usage</button>`;
    if (r.kind === "marketplace") return `<button class="btn btn--secondary btn--small" type="button" data-act="meterResend" data-key="${key}">Fix and resend</button>`;
    if (r.kind === "held" && /not registered/.test(r.detail)) {
      const metric = (M.scenario.meters || []).filter((m) => m.meter === r.meter).map((m) => m.metric)[0] || r.meter;
      const ks = M.scenario.contracts.filter((k) => k.lines.some((l) => l.metric === metric));
      return `<form class="meter-assign" data-form="meterAssign" data-service="${esc(r.service)}"><label class="sr-only" for="assign-${esc(r.service)}">Contract for ${esc(r.service)}</label><select class="input" id="assign-${esc(r.service)}" name="contract"><option value="">Choose a contract</option>${ks.map((k) => `<option value="${esc(k.id)}">${esc(M.custName(k.customer))} (${esc(k.id)})</option>`).join("")}</select><button class="btn btn--secondary btn--small" type="submit">Assign</button></form>`;
    }
    return "";
  }

  LL.views.metering = {
    page(M) {
      const all = M.T.meter_readings || [], kit = (M.T.meter_exceptions || []).filter((r) => A.launchHold(r) && r.status === "open"), ex = (M.T.meter_exceptions || []).filter((r) => !A.launchHold(r));
      const open = ex.filter((r) => r.status === "open"), done = ex.filter((r) => r.status !== "open");
      const month = A.monthOf(M.today);
      const metrics = [...new Set(all.map((r) => r.metric || r.meter))].sort((a, b) => (a === "compute_minutes" ? -1 : b === "compute_minutes" ? 1 : a < b ? -1 : 1));
      const metric = metrics.includes(LL.filters.meterMetric) ? LL.filters.meterMetric : metrics[0];
      const range = LL.filters.meterRange || "last";
      const inRange = (r) => range === "all" || A.monthOf(r.used_on) === (range === "this" ? month : prevMonth(month));
      const rows = all.filter((r) => (r.metric || r.meter) === metric && inRange(r));
      const total = A.sum(rows, (r) => Number(r.quantity));
      const chip = (which, value, label, on) => `<button class="chip" type="button" data-act="meterView" data-which="${which}" data-value="${esc(value)}" aria-pressed="${on}">${esc(label)}</button>`;

      const bar = (label, note, n, count, cls) => `<div class="meter-row${cls}"><span class="meter-row__label">${esc(label)}<small>${esc(note)}</small></span><span class="meter-row__track">${n ? `<span class="meter-row__fill" style="width:${(n / total) * 100}%"></span>` : ""}</span><span class="meter-row__n">${num(n)}</span><span class="meter-row__c">${num(count)} reading${count === 1 ? "" : "s"}</span></div>`;
      const stages = STAGES.map(([k, label, note]) => {
        const s = rows.filter((r) => r.stage === k), q = A.sum(s, (r) => Number(r.quantity));
        return { q, html: bar(label, note, q, s.length, k === "held" && q ? " is-held" : k === "invoiced" ? " is-end" : "") };
      });
      const adds = A.sum(stages, (s) => s.q) === total;
      const flow = `<section class="section"><div class="section__head"><h2 class="section__title">Every reading ends up in one place</h2><span class="section__note">${esc(name(metric))}, ${esc(unit(metric))}</span></div>
        <div class="surface"><div class="meter-filters"><div class="chips" role="group" aria-label="Meter">${metrics.map((m) => chip("meterMetric", m, name(m), m === metric)).join("")}</div>
        <div class="chips" role="group" aria-label="Usage dates">${chip("meterRange", "this", A.monthName(month), range === "this")}${chip("meterRange", "last", A.monthName(prevMonth(month)), range === "last")}${chip("meterRange", "all", "All", range === "all")}</div></div>
        ${rows.length ? bar("Received from the product", "Everything the meters sent", total, rows.length, " is-start") + stages.map((s) => s.html).join("") + `<p class="meter-sum">${U.badge(adds ? "Adds up" : "Does not add up", adds ? "good" : "bad")} The five places total ${num(A.sum(stages, (s) => s.q))}, and ${num(total)} was received.</p>` : `<p class="muted">No ${esc(name(metric).toLowerCase())} usage dated in this period yet.</p>`}</div></section>`;

      const worth = A.sum(open, (r) => A.cents(r.value));
      const status = `<div class="statusline" style="margin-bottom:var(--space-4)">${open.length ? U.badge(`${open.length} to work`, "attention") : U.badge("Nothing waiting", "good")}<span>${open.length ? `${worth ? `${A.money(worth)} of usage would go unpaid if nobody acted. ` : ""}Held usage has no price until it has a contract.` : "Everything the product metered is billed or waiting for month end."}${kit.length ? ` Usage of ${kit.length === 1 ? "one new feature is" : kit.length + " new features is"} held on purpose: see <a href="#/billing/launch">Launch readiness</a>.` : ""}</span></div>`;
      const cols = (last) => [
        { label: "Found", cls: "nowrap", html: (r) => A.longDate(r.found) },
        { label: "Problem", cls: "wrap", html: (r) => `${esc(KIND[r.kind])} <a class="row-link mono" href="#/controls">${CONTROL[r.kind]}</a><small class="meter-detail">${esc(detail(r))}</small>` },
        { label: "Customer or service", html: (r) => who(M, r) },
        { label: "Meter", html: (r) => esc(name(r.meter)) },
        { label: "Usage", num: true, html: (r) => (r.quantity && r.quantity !== "0" ? num(r.quantity) : "") },
        { label: "Worth", num: true, html: (r) => (r.value ? A.moneyS(r.value) : "") },
        last,
      ];
      const work = `<section class="section"><div class="section__head"><h2 class="section__title">To work</h2><span class="section__note">Usage that would be lost or billed wrong if nobody looked.</span></div><div class="surface surface--flush">${U.table(cols({ label: "Fix", html: (r) => fix(M, r) }), open, { emptyTitle: "Nothing to work", emptyBody: "Undo or reset the demo to bring the examples back." })}</div></section>`;
      const cleared = done.length ? `<section class="section"><div class="section__head"><h2 class="section__title">Cleared</h2><span class="section__note">Found, fixed and kept as evidence.</span></div><div class="surface surface--flush">${U.table(cols({ label: "Cleared", cls: "nowrap", html: (r) => (r.cleared_on ? A.longDate(r.cleared_on) : "Released") }), done, {})}</div></section>` : "";
      const checks = M.controls.filter((c) => ["C-04", "C-07", "C-42", "C-43", "C-44", "C-45"].includes(c.control_id));
      const ctl = `<details class="an-detail"><summary>Controls that check this</summary><section class="section"><div class="section__head"><h2 class="section__title">What checks this</h2><span class="section__note">Run on every replay.</span></div><div class="surface surface--flush">${U.table([
        { label: "Control", cls: "nowrap mono", html: (c) => esc(c.control_id) },
        { label: "What it does", html: (c) => esc(A.CONTROL_NAMES[c.control_id]) },
        { label: "Result", html: (c) => U.badge(c.result === "Pass" ? "Held" : "Failed", c.result === "Pass" ? "good" : "bad") },
        { label: "This run", cls: "wrap", html: (c) => `<span class="muted">${esc(c.note)}</span>` },
      ], checks, {})}</div></section></details>`;
      return { title: "Metering", work: true, sub: "From the product's readings to the invoice. Nobody complains about a bill that is too low, so this page looks for usage that never made it.", body: status + work + flow + cleared + ctl };
    },
  };
})();
