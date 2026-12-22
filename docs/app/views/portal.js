// Customer billing portal: the page a consumption customer sees. Same engine, same numbers, their side of it.
// Route: #/portal/<customer id>. Usage cost below is rated from the customer's own meter readings at the
// plan price in force that day; invoices, charges, credits and alerts come straight from the engine.
(function () {
  "use strict";
  const LL = window.LL, A = LL.A, esc = LL.esc, U = LL.ui;
  LL.act = LL.act || {}; LL.forms = LL.forms || {};

  // the fictional rate card (README: same shape as public consumption pricing, not anyone's real prices)
  const PLANS = [
    { name: "Basic", price: "0.0040", note: "For trying things out and small workloads." },
    { name: "Scale", price: "0.0055", note: "Autoscaling compute for production." },
    { name: "Enterprise", price: "0.0070", note: "Dedicated support and the strictest controls." },
  ];
  const METRIC = { compute_minutes: ["Compute", "unit-minute"], storage_gb: ["Storage", "GB-month, daily average"], egress_gb: ["Data transfer out", "GB"] };
  const metricName = (m) => (METRIC[m] ? METRIC[m][0] : m.replace(/_/g, " "));
  const metricUnit = (m) => (METRIC[m] ? METRIC[m][1] : "unit");
  const daysIn = (m) => Number(A.monthEnd(m).slice(8, 10));
  const prevMonth = (m) => { const [y, mo] = m.split("-").map(Number); return mo === 1 ? `${y - 1}-12` : `${y}-${String(mo - 1).padStart(2, "0")}`; };

  const portalCustomers = (M) => M.customers.filter((c) => c.payment_method === "card" || c.payment_method === "marketplace");
  const contractsOf = (M, id) => M.scenario.contracts.filter((k) => k.customer === id);

  // the plan and price in force on a line on a given day (latest plan change effective on or before it)
  function planOn(M, k, line, day) {
    const ch = M.scenario.events.filter((e) => e.type === "change_plan" && e.contract === k.id && e.line === line.id && e.date <= M.today && (e.date > e.effective ? e.date : e.effective) <= day)
      .sort((a, b) => (a.date < b.date ? -1 : 1)).pop();
    return ch ? { plan: ch.plan, pricing: ch.pricing } : { plan: line.plan || "", pricing: line.pricing };
  }

  // cost per day for a month, in cents, from the readings billed to the customer (flat and daily-average lines)
  function dailyCost(M, id, month) {
    const days = new Array(daysIn(month)).fill(0);
    for (const k of contractsOf(M, id)) {
      for (const l of k.lines.filter((x) => x.kind === "usage")) {
        for (const e of M.T.meter_readings.filter((x) => (x.stage === "open" || x.stage === "invoiced") && x.contract === k.id && x.metric === l.metric && x.used_on.slice(0, 7) === month)) {
          const p = planOn(M, k, l, e.used_on).pricing;
          if (!p || !p.unit_price) continue;
          const dollars = p.type === "daily_average" ? (e.quantity * Number(p.unit_price)) / days.length : e.quantity * Number(p.unit_price);
          days[Number(e.used_on.slice(8, 10)) - 1] += Math.round(dollars * 100);
        }
      }
    }
    return days;
  }

  function spendAlertOf(M, id) {
    const set = M.scenario.events.filter((e) => e.type === "set_spend_alert" && e.customer === id && e.date <= M.today).pop();
    const v = set ? set.amount : M.custById[id].spend_alert;
    return v ? A.cents(v) : 0;
  }

  function openFailedCharges(M, id) {
    const ev = (M.T.billing_events || []).filter((e) => e.customer === id);
    return ev.filter((e) => e.event === "charge failed" && !ev.some((x) => x.event === "card charged on retry" && x.reference === e.reference && x.date >= e.date));
  }

  // ---- chart: cumulative spend this month against the alert line, with the pace to month end ----
  function paceChart(days, todayIdx, alert, projected, lastDays) {
    const W = 640, H = 200, L = 8, R = 150, T = 16, B = 28;
    const cum = []; days.reduce((s, v, i) => (cum[i] = s + v), 0);
    const actual = cum.slice(0, todayIdx + 1);
    // last month, stretched to this month's length, as a quiet reference
    const lastCum = []; (lastDays || []).reduce((s, v, i) => (lastCum[i] = s + v), 0);
    const lastTotal = lastCum.length ? lastCum[lastCum.length - 1] : 0;
    const top = Math.max(alert, projected, lastTotal, actual[actual.length - 1] || 0, 1) * 1.08;
    const x = (i) => L + ((W - L - R) * (i + 1)) / days.length, y = (v) => T + (H - T - B) * (1 - v / top);
    const pts = actual.map((v, i) => `${x(i).toFixed(1)},${y(v).toFixed(1)}`).join(" ");
    const last = actual.length ? actual[actual.length - 1] : 0;
    const proj = `${x(todayIdx).toFixed(1)},${y(last).toFixed(1)} ${x(days.length - 1).toFixed(1)},${y(projected).toFixed(1)}`;
    const end = x(days.length - 1);
    const label = (yy, txt, cls) => `<text x="${end + 8}" y="${yy + 4}" class="${cls}">${esc(txt)}</text>`;
    // keep the two right-hand labels apart
    const xl = (i) => L + ((W - L - R) * (i + 1)) / lastCum.length;
    const lastPts = lastCum.map((v, i) => `${xl(i).toFixed(1)},${y(v).toFixed(1)}`).join(" ");
    // right-hand labels, nudged apart so they never overlap
    const labels = [{ y: y(projected), t: "Pace " + C(projected), c: "pace__lbl pace__lbl--ink" }];
    if (alert) labels.push({ y: y(alert), t: "Alert " + C(alert), c: "pace__lbl" });
    if (lastTotal) labels.push({ y: y(lastTotal), t: "Last month " + C(lastTotal), c: "pace__lbl" });
    labels.sort((a, b) => a.y - b.y);
    for (let i = 1; i < labels.length; i++) if (labels[i].y - labels[i - 1].y < 16) labels[i].y = labels[i - 1].y + 16;
    return `<svg class="pace" viewBox="0 0 ${W} ${H}" role="img" aria-label="Spend so far this month ${A.money(last)}, on pace for ${A.money(projected)}${alert ? `, spend alert at ${A.money(alert)}` : ""}.">
      <line x1="${L}" x2="${end}" y1="${H - B}" y2="${H - B}" class="pace__axis"/>
      ${alert ? `<line x1="${L}" x2="${end}" y1="${y(alert)}" y2="${y(alert)}" class="pace__alert"/>` : ""}
      ${lastPts ? `<polyline points="${L},${y(0)} ${lastPts}" class="pace__last"/>` : ""}
      <polyline points="${proj}" class="pace__proj"/>
      ${pts ? `<polyline points="${x(-1)},${y(0)} ${pts}" class="pace__line"/>` : ""}
      <circle cx="${x(todayIdx)}" cy="${y(last)}" r="3.5" class="pace__dot"/>
      ${labels.map((l) => label(l.y, l.t, l.c)).join("")}
      <text x="${L}" y="${H - 8}" class="pace__tick">1</text><text x="${x(todayIdx)}" y="${H - 8}" text-anchor="middle" class="pace__tick">Today</text><text x="${end}" y="${H - 8}" text-anchor="end" class="pace__tick">${days.length}</text>
    </svg>`;
  }
  const C = (c) => LL.charts.short(c);

  function meter(label, used, cap, note, key, calm) {
    const pct = cap ? Math.min(100, Math.round((used / cap) * 100)) : 0;
    const from = LL._meter && LL._meter[key] != null ? LL._meter[key] : pct;
    return `<div class="bullet"><div class="bullet__head"><span class="bullet__label">${esc(label)}</span><span class="bullet__value">${A.money(used)} of ${A.money(cap)}</span></div>
      <div class="bullet__track"><span class="bullet__band bullet__band--0" style="left:0;width:100%"></span><span class="bullet__bar bullet__bar--grow${pct >= 90 && !calm ? " is-attention" : ""}" data-key="${esc(key)}" data-to="${pct}" style="width:${from}%"></span></div>
      <div class="bullet__note">${esc(note)}</div></div>`;
  }
  function grow(root) {
    LL._meter = LL._meter || {};
    const bars = Array.from(root.querySelectorAll(".bullet__bar--grow"));
    requestAnimationFrame(() => requestAnimationFrame(() => bars.forEach((b) => { b.style.width = b.dataset.to + "%"; LL._meter[b.dataset.key] = Number(b.dataset.to); })));
  }

  LL.views.portal = {
    page(M, route) {
      const list = portalCustomers(M);
      const id = route.a && M.custById[route.a] ? route.a : (list.find((c) => c.id === "CU-11") || list[0] || {}).id;
      if (!id) return { title: "Customer billing page", body: U.empty("No self-serve customers", "Only card and marketplace customers have a billing page.") };
      const cust = M.custById[id], name = M.custName(id), method = cust.payment_method;
      const month = A.monthOf(M.today), last = prevMonth(month), todayIdx = Number(M.today.slice(8, 10)) - 1;
      const days = dailyCost(M, id, month), mtd = A.sum(days, (v) => v);
      const lastTotal = A.sum(dailyCost(M, id, last), (v) => v);
      const elapsed = todayIdx + 1, projected = Math.round((mtd / elapsed) * days.length);
      const alert = spendAlertOf(M, id);
      const payg = (M.T.payg || []).find((r) => r.customer === id);
      const suspended = payg && payg.suspended === "true";
      const failed = openFailedCharges(M, id);
      const ks = contractsOf(M, id);
      const mp = cust.marketplace;

      const switcher = `<form class="portal-bar" data-form="noop" novalidate><span class="portal-bar__label">Customer view</span>
        <label class="sr-only" for="f-portal">Show the billing page of</label>
        <select class="select" id="f-portal" data-onchange="portalSwitch">${list.map((c) => `<option value="${esc(c.id)}"${c.id === id ? " selected" : ""}>${esc(c.name)}</option>`).join("")}</select>
        <span class="portal-bar__note">This is the page ${esc(name)} sees. Every number comes from the same engine as the rest of the console.</span>
        <a class="row-link" href="#/customers/${esc(id)}">Back to the finance view</a></form>`;

      const banners = [
        suspended ? `<div class="notice notice--bad"><strong>Your account is paused.</strong> A card charge failed more than 14 days ago, so new usage isn't being accepted. Retry the charge below to turn everything back on.</div>` : "",
        failed.length && !suspended ? `<div class="notice notice--attention"><strong>Your last card charge didn't go through.</strong> ${esc(failed.map((f) => `${f.reference} for ${A.money(A.cents(f.amount))}`).join(", "))}. Please retry by ${esc(A.longDate(A.addDays(failed[0].date, 14)))} to keep your service running.</div>` : "",
      ].join("");

      const verdict = !mtd ? "No usage yet this month" : alert ? (projected > alert ? `On pace for ${A.money0(projected)}, over your ${A.money0(alert)} alert` : `On pace for ${A.money0(projected)}, under your ${A.money0(alert)} alert`) : `On pace for ${A.money0(projected)} this month`;
      const plane = `<section class="today-plane portal-plane" aria-label="This month">
        <div class="today-plane__text"><span class="today-plane__label">${esc(A.monthLabel(month))}, through ${esc(A.longDate(M.today))}</span>
          <span class="today-plane__date">${esc(verdict)}</span>
          <span class="today-plane__note">${A.money(mtd)} used so far. Last month came to ${A.money(lastTotal)}.</span></div>
        <div class="today-plane__act"><button class="btn btn--primary" type="button" data-act="portalBusyDay" data-customer="${esc(id)}" ${suspended ? "disabled" : ""}>Add a busy day of usage</button>
          <span class="today-plane__hint">Demo only: records three times your usual daily usage for today, so you can watch ${method === "card" ? "your alerts and the card threshold" : "your alerts and credits"} react.</span></div>
      </section>`;

      const chart = `<section class="section"><div class="surface">
        <h2 class="chart-title">${esc(verdict)}</h2>
        <p class="chart-sub">Spend so far this month at your plan's prices (dark), the pace to month end (dashed) and last month (gray). Alerts never stop your service.</p>
        ${paceChart(days, todayIdx, alert, projected, dailyCost(M, id, last))}</div></section>`;

      // plan and prices
      const lines = ks.flatMap((k) => k.lines.filter((l) => l.kind === "usage").map((l) => ({ k, l, now: planOn(M, k, l, M.today) })));
      const compute = lines.find((x) => x.l.metric === "compute_minutes");
      const planNow = compute ? compute.now.plan : "";
      const planHtml = `<div class="surface"><h2 class="section__title">Your plan: ${esc(planNow || "Custom")}</h2>
        ${U.table([
          { label: "What you use", html: (x) => esc(metricName(x.l.metric)) },
          { label: "Price", num: true, html: (x) => (x.now.pricing && x.now.pricing.unit_price ? `$${esc(x.now.pricing.unit_price)}` : "Tiered") },
          { label: "Per", html: (x) => `<span class="muted">${esc(metricUnit(x.l.metric))}</span>` },
        ], lines)}
        ${compute && !suspended ? `<form data-form="portalPlan" data-contract="${esc(compute.k.id)}" data-line="${esc(compute.l.id)}" class="section" novalidate>
          <fieldset class="plan-pick"><legend class="field__label">Change plan</legend>
          ${PLANS.map((p) => `<label class="plan-pick__opt${p.name === planNow ? " is-current" : ""}"><input type="radio" name="plan" value="${p.name}"${p.name === planNow ? " checked" : ""}> <span><b>${p.name}</b> $${p.price} per compute unit-minute${p.name === planNow ? " (current)" : ""}<br><span class="muted">${esc(p.note)}</span></span></label>`).join("")}
          </fieldset><div class="field__error" data-error-for="plan" role="alert"></div>
          <div class="form-actions"><button class="btn btn--secondary" type="submit">Switch from today</button></div>
          <p class="muted" style="font-size:var(--text-xs)">Days before today stay on your current plan. A switch never reprices past usage.</p></form>` : ""}</div>`;

      // payment
      let payHtml;
      if (method === "card") {
        const cap = payg ? A.cents(payg.threshold) : 0, used = payg ? A.cents(payg.uninvoiced) : 0;
        payHtml = `<div class="surface"><h2 class="section__title">How you pay: card on file</h2>
          <p class="muted">We charge your card at the end of each month, or sooner whenever unbilled usage reaches your threshold. The threshold rises as charges go through: $1,000, then $5,000, then $10,000.</p>
          ${payg ? meter("Unbilled usage", used, cap, `${payg.threshold_invoices_paid} early charge${payg.threshold_invoices_paid === "1" ? "" : "s"} paid so far`, "portal-" + id) : ""}
          ${failed.length ? `<div class="form-actions">${failed.map((f) => `<button class="btn btn--primary" type="button" data-act="portalRetry" data-invoice="${esc(f.reference)}">Retry ${esc(f.reference)}</button>`).join("")}</div>` : ""}</div>`;
      } else {
        payHtml = `<div class="surface"><h2 class="section__title">How you pay: ${esc(mp ? mp.name : "")} Marketplace</h2>
          <p class="muted">Your usage appears on your ${esc(mp ? mp.name : "marketplace")} bill and counts toward any commitment you have there. You don't pay Northbeam directly.</p></div>`;
      }

      // credits
      const credits = [];
      // straight from the engine: what is left in each pool after this month's usage so far
      for (const r of (M.T.credit_pools || []).filter((x) => ks.some((k) => k.id === x.contract))) {
        const funded = A.cents(r.funded), left = A.cents(r.remaining);
        credits.push({ kind: r.kind === "trial" ? "Free trial credits" : "Prepaid commitment", funded, used: funded - left, expires: r.expires, expired: r.expired === "true", key: `${r.contract}-${r.line}` });
      }
      const creditHtml = credits.length ? `<section class="section"><div class="section__head"><h2 class="section__title">Credits</h2><span class="section__note">Usage draws the credit that expires first.</span></div><div class="surface">${credits.map((c) =>
        meter(c.kind, c.used, c.funded, c.expired ? `Expired ${A.longDate(c.expires)}${c.funded > c.used ? `; ${A.money(c.funded - c.used)} went unused` : ""}` : (c.funded - c.used > 0 ? `${A.money(c.funded - c.used)} left, expires ${A.longDate(c.expires)}` : `All used. New usage bills at your plan's prices.`), c.key, true)).join("")}</div></section>` : "";

      // alerts
      const alertForm = `<form data-form="portalAlert" data-customer="${esc(id)}" class="portal-alert" novalidate>
        ${U.field({ name: "spend_alert", label: "Email me when this month's usage reaches", hint: "We'll write at 50, 75, 90 and 100 percent. Usage is never cut off. Enter 0 to turn alerts off.", html: U.input("spend_alert", { value: alert ? (alert / 100).toFixed(2) : "", inputmode: "decimal", placeholder: "6,000.00" }) })}
        <div class="form-actions"><button class="btn btn--secondary" type="submit">Save alert</button></div></form>`;
      const sent = (M.T.alerts || []).filter((a) => a.customer === id && a.date <= M.today).slice().reverse().slice(0, 8);
      const alertHtml = `<section class="section"><div class="section__head"><h2 class="section__title">Alerts</h2><span class="section__note">${alert ? `Set at ${A.money(alert)} a month` : "No spend alert set"}</span></div>
        <div class="grid"><div class="col-5"><div class="surface">${alertForm}</div></div>
        <div class="col-7"><div class="surface surface--flush">${U.table([
          { label: "Date", cls: "nowrap", html: (a) => A.longDate(a.date) },
          { label: "What we told you", cls: "wrap", html: (a) => esc(a.alert === "spend" ? `Usage hit ${a.percent}% of your ${A.money0(A.cents(a.base))} alert` : `${a.percent}% of your ${a.alert} used`) },
          { label: "At", num: true, html: (a) => A.money(A.cents(a.amount)) },
        ], sent, { emptyTitle: "No alerts sent yet", emptyBody: "" })}</div></div></div></section>`;

      // invoices and charges
      const invs = M.T.invoices.filter((i) => i.customer === id).slice().sort((a, b) => (a.invoice_date < b.invoice_date ? 1 : a.invoice_date > b.invoice_date ? -1 : a.invoice < b.invoice ? 1 : -1)).slice(0, 12);
      const failedSet = new Set(failed.map((f) => f.reference));
      const status = (i) => {
        if (failedSet.has(i.invoice)) return U.badge("Charge failed", "attention");
        if (i.payer === "marketplace") return U.badge(`On your ${mp ? mp.name : "marketplace"} bill`);
        if (A.cents(i.open_ar) === 0) return U.badge(i.payer === "card" ? "Charged to card" : "Paid", "good");
        return U.badge(`Due ${A.longDate(i.due_date)}`);
      };
      const invHtml = `<section class="section"><div class="section__head"><h2 class="section__title">Invoices and charges</h2><span class="section__note">An early charge is marked "part of the month".</span></div><div class="surface surface--flush">${U.table([
        { label: "Date", cls: "nowrap", html: (i) => A.longDate(i.invoice_date) },
        { label: "Invoice", html: (i) => `<span class="mono">${esc(i.invoice)}</span>` },
        { label: "For", html: (i) => { const l = (ks.find((k) => k.id === i.contract) || { lines: [] }).lines.find((x) => x.id === i.line); const m = (i.invoice.match(/(\d{4}-\d{2})(-S\d+)?$/) || []); return esc(`${l && l.metric ? metricName(l.metric) : "Credits"}, ${m[1] ? A.monthLabel(m[1]) : ""}${m[2] ? ", part of the month" : ""}`); } },
        ...(invs.some((i) => A.cents(i.prepaid_credit_applied)) ? [{ label: "Credit used", num: true, html: (i) => (A.cents(i.prepaid_credit_applied) ? A.money(A.cents(i.prepaid_credit_applied)) : "") }] : []),
        { label: "Amount", num: true, html: (i) => A.money(A.cents(i.amount)) },
        { label: "Status", html: status },
      ], invs, { emptyTitle: "No invoices yet", emptyBody: "Your first invoice goes out at the end of the month." })}</div></section>`;

      const body = switcher + banners + plane + chart +
        `<div class="grid section"><div class="col-6">${planHtml}</div><div class="col-6">${payHtml}</div></div>` + creditHtml + alertHtml + invHtml;
      return { title: `${name}: billing`, crumbs: [["Customers", "#/customers"], [name, "#/customers/" + id], ["Billing page"]], work: false, sub: "Usage, plan, credits, alerts and invoices, as the customer sees them.", body, bind: grow };
    },
  };

  LL.act.portalSwitch = (el) => LL.go("portal/" + el.value);

  LL.act.portalBusyDay = function (el) {
    const M = LL.M, id = el.dataset.customer;
    const events = [];
    let n = 0;
    for (const k of contractsOf(M, id)) for (const l of k.lines.filter((x) => x.kind === "usage" && x.metric === "compute_minutes")) {
      const ev = M.scenario.events.filter((e) => e.type === "usage" && e.contract === k.id && e.metric === l.metric);
      if (!ev.length) continue;
      const m = ev.map((e) => e.date.slice(0, 7)).sort().pop();
      const perDay = A.sum(ev.filter((e) => e.date.startsWith(m)), (e) => e.quantity) / daysIn(m);
      const qty = Math.max(1, Math.round(perDay * 3));
      events.push({ ev: A.ev.usage(M.today, { event_id: `PORTAL-${String(LL.state.seq + 1 + n++).padStart(4, "0")}`, contract: k.id, metric: l.metric, quantity: qty }), label: `Busy day: ${qty.toLocaleString("en-US")} ${metricUnit(l.metric)}s on ${k.id}` });
    }
    if (!events.length) { LL.toast(`${M.custName(id)} has no compute usage to repeat yet.`, {}); return; }
    LL.commit({ events, msg: (b, a) => {
      const nb = (x) => (x.T.alerts || []).filter((r) => r.customer === id).length, nt = (x) => (x.T.billing_events || []).filter((r) => r.customer === id && r.event === "threshold invoice").length;
      const parts = [`Recorded a busy day for ${a.custName(id)}.`];
      if (nt(a) > nt(b)) parts.push("Unbilled usage reached the threshold, so the card was charged early.");
      if (nb(a) > nb(b)) { const r = (a.T.alerts || []).filter((x) => x.customer === id).pop(); parts.push(r.alert === "spend" ? `A ${r.percent}% spend alert went out.` : `A ${r.percent}% ${r.alert} alert went out.`); }
      return parts.join(" ");
    } });
  };

  LL.act.portalRetry = function (el) {
    const inv = el.dataset.invoice;
    LL.commit({ events: [{ ev: { date: LL.M.today, type: "charge_retry", invoice: inv }, label: `Customer retried the card charge on ${inv}` }], msg: () => `Charge on ${inv} retried and collected.` });
  };

  LL.forms.portalPlan = function (f) {
    const M = LL.M, pick = (f.querySelector("input[name=plan]:checked") || {}).value;
    const k = M.scenario.contracts.find((x) => x.id === f.dataset.contract), l = k && k.lines.find((x) => x.id === f.dataset.line);
    const now = planOn(M, k, l, M.today).plan;
    if (!pick || pick === now) { U.showErrors(f, { plan: pick ? `You're already on ${pick}.` : "Choose a plan." }); return; }
    const p = PLANS.find((x) => x.name === pick);
    const ev = { date: M.today, type: "change_plan", contract: k.id, line: l.id, effective: M.today, plan: p.name, pricing: { type: "flat", unit_price: p.price } };
    LL.commit({ events: [{ ev, label: `${M.custName(k.customer)} switched to ${p.name} from ${A.longDate(M.today)}` }], msg: () => `Switched to ${p.name} from today. Usage before today was billed on ${now}.` });
  };

  LL.forms.portalAlert = function (f) {
    const id = f.dataset.customer, raw = U.val(f, "spend_alert").replace(/[$,\s]/g, "");
    if (!/^\d+(\.\d{1,2})?$/.test(raw)) { U.showErrors(f, { spend_alert: "Enter an amount such as 6000, or 0 to turn alerts off." }); return; }
    U.showErrors(f, {});
    const amount = Number(raw).toFixed(2);
    LL.commit({ events: [{ ev: { date: LL.M.today, type: "set_spend_alert", customer: id, amount }, label: Number(amount) ? `${LL.M.custName(id)} set a spend alert at ${A.moneyS(amount)}` : `${LL.M.custName(id)} turned spend alerts off` }],
      msg: () => (Number(amount) ? `Spend alert saved at ${A.moneyS(amount)}. Alerts start fresh for this month.` : "Spend alerts are off. Usage was never capped, and still isn't.") });
  };
})();
