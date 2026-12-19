// Customers and contracts.
(function () {
  "use strict";
  const LL = window.LL, A = LL.A, esc = LL.esc, U = LL.ui;

  const statusBadge = (s) => s === "active" ? U.badge("Active", "good") : s === "credit_hold" ? U.badge("Credit hold", "attention") : U.badge("Draft");
  const custStats = (M, id) => {
    const inv = M.T.invoices.filter((i) => i.customer === id);
    const ar = A.sum(inv, (i) => A.cents(i.open_ar));
    const pd = A.sum(M.pastDue.filter((r) => r.customer === id), (r) => A.cents(r.amount));
    const ks = M.T.contracts.filter((k) => k.customer === id);
    const hold = ks.some((k) => k.status === "credit_hold");
    return { inv, ar, pd, ks, hold, status: hold ? "On credit hold" : pd > 0 ? "Past due" : "In good standing" };
  };
  const statusPill = (s) => s === "On credit hold" ? U.badge(s, "attention") : s === "Past due" ? U.badge(s, "attention") : U.badge(s);

  function linesText(k) {
    return k.lines.map((l) => {
      const bits = [l.kind.replace(/_/g, " ")];
      if (l.amount) bits.push(A.moneyS(l.amount));
      if (l.billing) bits.push(l.billing.replace(/_/g, " "));
      if (l.metric) bits.push(l.metric);
      return bits.join(", ");
    });
  }

  // ---- customers ----
  LL.views.customers = {
    page(M, route) {
      if (route.a) return customerDetail(M, route.a);
      const q = (LL.filters.customers || "").toLowerCase();
      const rows = M.customers.filter((c) => !q || c.name.toLowerCase().includes(q) || c.id.toLowerCase().includes(q)).map((c) => ({ c, s: custStats(M, c.id) }));
      const total = A.sum(rows, (r) => r.s.ar);
      const top = rows.slice().sort((a, b) => b.s.ar - a.s.ar)[0];
      const body = `<div class="filters"><label class="sr-only" for="f-cq">Filter customers</label><input class="input" id="f-cq" data-filter="customers" placeholder="Filter customers" value="${esc(LL.filters.customers || "")}"></div>
        <div class="surface surface--flush">${U.table([
          { label: "Customer", html: (r) => U.link("#/customers/" + r.c.id, r.c.name) },
          { label: "Credit limit ($)", num: true, html: (r) => A.moneyS(r.c.credit_limit).slice(1) },
          { label: "Open AR ($)", num: true, html: (r) => A.money(r.s.ar).slice(1) },
          { label: "Past due ($)", num: true, html: (r) => (r.s.pd ? `<span class="is-attention">${A.money(r.s.pd).slice(1)}</span>` : "0.00") },
          { label: "Contracts", num: true, html: (r) => r.s.ks.length },
          { label: "Status", html: (r) => statusPill(r.s.status) },
        ], rows, { emptyTitle: "No customers match", emptyBody: "Clear the filter to see everyone." })}</div>
        ${LL.anBlocks ? LL.anBlocks.behavior(M) : ""}`;
      return { title: "Customers", work: true, sub: `${M.customers.length} customers. ${top ? `${top.c.name} has the most open AR, ${A.money(top.s.ar)} of ${A.money(total)}.` : ""}`, body };
    },
  };

  function customerDetail(M, id) {
    const c = M.custById[id];
    if (!c) return { title: "Customer not found", crumbs: [["Customers", "#/customers"]], body: U.empty("No such customer", "Go back to the customer list.") };
    const s = custStats(M, id);
    const pays = M.payments.filter((p) => p.customer === id);
    const evs = M.scenario.events.map((e, n) => ({ e, n, you: n >= LL.company.events.length })).filter((x) => A.eventCustomer(x.e, M) === id).sort((a, b) => a.e.date < b.e.date ? 1 : a.e.date > b.e.date ? -1 : b.n - a.n);
    const body = `
      <div class="grid"><div class="col-3"><div class="kpi"><span class="kpi__label">Open AR</span><span class="kpi__value">${A.money0(s.ar)}</span><span class="kpi__cmp">${A.money(s.pd)} past due</span></div></div>
        <div class="col-3"><div class="kpi"><span class="kpi__label">Credit limit</span><span class="kpi__value">${A.money0(A.cents(c.credit_limit))}</span><span class="kpi__cmp">Terms: ${esc(c.terms)}</span></div></div>
        <div class="col-6"><div class="kpi"><span class="kpi__label">Status</span><span class="kpi__value" style="font-size:var(--text-section)">${esc(s.status)}</span><span class="kpi__cmp">${s.ks.length} contract${s.ks.length === 1 ? "" : "s"}</span></div></div></div>
      <section class="section"><div class="section__head"><h2 class="section__title">Contracts</h2></div><div class="surface surface--flush">${U.table([
        { label: "Contract", html: (k) => U.link("#/contracts/" + k.contract, k.contract) },
        { label: "Lines", cls: "wrap", html: (k) => esc(linesText(M.contractById[k.contract]).join("; ")) },
        { label: "Term", html: (k) => `${A.longDate(k.start)} to ${A.longDate(k.end)}` },
        { label: "Status", html: (k) => statusBadge(k.status) },
      ], s.ks)}</div></section>
      <section class="section"><div class="section__head"><h2 class="section__title">Invoices</h2></div><div class="surface surface--flush">${U.table([
        { label: "Invoice", html: (i) => `<button type="button" class="link-btn" data-act="openInvoice" data-id="${esc(i.invoice)}">${esc(i.invoice)}</button>` },
        { label: "Dated", html: (i) => A.longDate(i.invoice_date) },
        { label: "Due", html: (i) => A.longDate(i.due_date) },
        { label: "Amount ($)", num: true, html: (i) => A.moneyS(i.amount).slice(1) },
        { label: "Open ($)", num: true, html: (i) => A.moneyS(i.open_ar).slice(1) },
        { label: "Deduction ($)", num: true, html: (i) => A.moneyS(i.open_deduction).slice(1) },
      ], s.inv, { emptyTitle: "No invoices yet", emptyBody: s.hold ? "This customer's contract is on credit hold, so nothing is billed." : "" })}</div></section>
      <section class="section"><div class="section__head"><h2 class="section__title">Payments</h2></div><div class="surface surface--flush">${U.table([
        { label: "Payment", html: (p) => esc(p.payment_id) }, { label: "Received", html: (p) => A.longDate(p.date) },
        { label: "Amount ($)", num: true, html: (p) => A.moneyS(p.amount).slice(1) }, { label: "Unapplied ($)", num: true, html: (p) => A.moneyS(p.unapplied).slice(1) },
        { label: "Status", html: (p) => (p.status === "applied" ? U.badge("Applied", "good") : p.status === "rejected-duplicate" ? U.badge("Rejected duplicate", "bad") : U.badge(p.status, "attention")) },
      ], pays, { emptyTitle: "No payments yet" })}</div></section>
      <section class="section"><div class="section__head"><h2 class="section__title">What happened</h2><span class="section__note">Events that touched this customer, newest first</span></div><div class="surface surface--flush">${U.table([
        { label: "Date", cls: "nowrap", html: (x) => A.longDate(x.e.date) }, { label: "Event", cls: "wrap", html: (x) => esc(A.describeEvent(x.e, M)) },
        { label: "By", html: (x) => (x.you ? U.badge("you") : "") },
      ], evs)}</div></section>`;
    const portal = c.payment_method === "card" || c.payment_method === "marketplace";
    return { title: c.name, crumbs: [["Customers", "#/customers"], [c.name]], work: false, sub: `${c.id}. ${s.status}.`, body, actions: portal ? `<a class="btn btn--secondary" href="#/portal/${esc(c.id)}">See their billing page</a>` : "" };
  }

  // ---- contracts ----
  LL.views.contracts = {
    page(M, route) {
      if (route.a) return contractDetail(M, route.a);
      const q = (LL.filters.contracts || "").toLowerCase();
      const rows = M.T.contracts.filter((k) => !q || (k.contract + " " + M.custName(k.customer)).toLowerCase().includes(q));
      const body = `<div class="filters"><label class="sr-only" for="f-kq">Filter contracts</label><input class="input" id="f-kq" data-filter="contracts" placeholder="Filter contracts" value="${esc(LL.filters.contracts || "")}"></div>
        <div class="surface surface--flush">${U.table([
          { label: "Contract", html: (k) => U.link("#/contracts/" + k.contract, k.contract) },
          { label: "Customer", html: (k) => esc(M.custName(k.customer)) },
          { label: "Lines", cls: "wrap", html: (k) => esc(linesText(M.contractById[k.contract]).join("; ")) },
          { label: "Start", html: (k) => A.longDate(k.start) }, { label: "End", html: (k) => A.longDate(k.end) },
          { label: "Fixed value ($)", num: true, html: (k) => A.moneyS(k.fixed_value).slice(1) },
          { label: "Status", html: (k) => statusBadge(k.status) },
        ], rows, { emptyTitle: "No contracts match" })}</div>`;
      return { title: "Contracts", work: true, sub: `${M.T.contracts.filter((k) => k.status === "active").length} active${M.holds.length ? `, ${M.holds.length} on credit hold` : ""}.`, body };
    },
  };

  function contractDetail(M, id) {
    const k = M.contractById[id], row = M.contractRows[id];
    if (!k) return { title: "Contract not found", crumbs: [["Contracts", "#/contracts"]], body: U.empty("No such contract", "Go back to the contract list.") };
    const obl = M.T.obligations.filter((o) => o.contract === id);
    const usageLines = k.lines.filter((l) => l.kind === "usage" || l.kind === "commit");
    const invs = M.T.invoices.filter((i) => i.contract === id);
    const hold = row.status === "credit_hold";
    const body = `
      <div class="grid"><div class="col-8"><div class="surface"><dl class="defs">
        <dt>Customer</dt><dd><a href="#/customers/${esc(k.customer)}">${esc(M.custName(k.customer))}</a></dd>
        <dt>Status</dt><dd>${statusBadge(row.status)}</dd><dt>Signed</dt><dd>${A.longDate(k.signed)}</dd>
        <dt>Term</dt><dd>${A.longDate(k.start)} to ${A.longDate(k.end)}</dd><dt>Fixed value</dt><dd>${A.moneyS(row.fixed_value)}</dd></dl></div></div></div>
      ${hold ? `<section class="section"><div class="notice notice--attention"><b>Credit hold.</b> The customer's exposure plus this contract's fixed value is over the credit limit, so nothing is billed and its events are skipped. A person with authority can release it.
        <form data-form="creditApprove" data-contract="${esc(id)}" class="section" style="margin-top:var(--space-4)" novalidate>${U.field({ name: "approved_by", label: "Approved by", html: U.input("approved_by", { placeholder: "Name of approver" }) })}<div class="form-actions"><button class="btn btn--primary" type="submit">Release credit hold</button></div></form></div></section>` : ""}
      <section class="section"><div class="section__head"><h2 class="section__title">Lines</h2></div><div class="surface surface--flush">${U.table([
        { label: "Line", html: (l) => esc(l.id) }, { label: "Kind", html: (l) => esc(l.kind.replace(/_/g, " ")) },
        { label: "Billing", html: (l) => esc((l.billing || (l.kind === "usage" || l.kind === "commit" ? "monthly in arrears" : l.kind === "prepaid_credits" || l.kind === "services" ? "on start date" : l.kind === "data_license" ? "on delivery" : "")).replace(/_/g, " ")) },
        { label: "Metric", html: (l) => esc(l.metric || "") }, { label: "Amount ($)", num: true, html: (l) => (l.amount ? A.moneyS(l.amount).slice(1) : "") },
        { label: "Pricing", cls: "wrap", html: (l) => esc(l.pricing ? (l.pricing.type === "tiered" ? "tiered: " + l.pricing.tiers.map((t) => `${t.up_to ? "up to " + t.up_to.toLocaleString("en-US") : "above"} at $${t.unit_price}`).join(", ") : `${l.pricing.type.replace("_", " ")} at $${l.pricing.unit_price}`) : "") },
      ], k.lines)}</div></section>
      <section class="section"><div class="section__head"><h2 class="section__title">Revenue obligations</h2><span class="section__note">Allocated, recognized and remaining, from the engine</span></div><div class="surface surface--flush">${U.table([
        { label: "Line", html: (o) => esc(o.line) }, { label: "Kind", html: (o) => esc(o.kind.replace(/_/g, " ")) },
        { label: "Allocated ($)", num: true, html: (o) => A.moneyS(o.allocated_price).slice(1) }, { label: "Recognized ($)", num: true, html: (o) => A.moneyS(o.recognized).slice(1) },
        { label: "Remaining ($)", num: true, html: (o) => A.moneyS(o.remaining).slice(1) },
      ], obl, { emptyTitle: "No fixed-fee obligations", emptyBody: "Usage and commit lines earn revenue as they are used, at each close." })}</div></section>
      ${usageLines.length && !hold ? `<section class="section"><div class="section__head"><h2 class="section__title">Record usage</h2><span class="section__note">Usage is billed at the next close. Counts as a usage event.</span></div>
        <div class="surface"><form data-form="usage" data-contract="${esc(id)}" novalidate>
          <div class="field-row">${U.field({ name: "line", label: "Metric", html: U.select("line", usageLines.map((l) => ({ v: l.metric, l: `${l.metric} (${l.kind})` })), usageLines[0].metric) })}
          ${U.field({ name: "quantity", label: "Quantity", html: U.input("quantity", { inputmode: "numeric", placeholder: "e.g. 250000" }) })}</div>
          ${U.field({ name: "date", label: "Usage date", hint: "Pick the last day of a closed month to see the cutoff control move it to the next open month.", html: U.select("date", [{ v: M.today, l: "Today, " + A.longDate(M.today) }].concat(M.months.filter((m) => m.status === "closed").map((m) => ({ v: m.end, l: `End of ${A.monthLabel(m.month)} (closed)` }))), M.today) })}
          <div class="form-actions"><button class="btn btn--primary" type="submit">Record usage</button>${LL.lastUsage && LL.lastUsage.contract === id ? `<button class="btn btn--secondary" type="button" data-act="resendUsage">Send the same event again (${esc(LL.lastUsage.ev.event_id)})</button>` : ""}</div></form></div></section>` : ""}
      <section class="section"><div class="section__head"><h2 class="section__title">Invoices</h2></div><div class="surface surface--flush">${U.table([
        { label: "Invoice", html: (i) => `<button type="button" class="link-btn" data-act="openInvoice" data-id="${esc(i.invoice)}">${esc(i.invoice)}</button>` },
        { label: "Dated", html: (i) => A.longDate(i.invoice_date) }, { label: "Amount ($)", num: true, html: (i) => A.moneyS(i.amount).slice(1) },
        { label: "Open ($)", num: true, html: (i) => A.moneyS(i.open_ar).slice(1) },
      ], invs, { emptyTitle: "No invoices yet" })}</div></section>`;
    return { title: `${id} ${M.custName(k.customer)}`, crumbs: [["Contracts", "#/contracts"], [id]], work: false, sub: "", body };
  }

  // ---- forms ----
  LL.forms.usage = function (f) {
    const M = LL.M, id = f.dataset.contract, errs = {};
    const qty = U.val(f, "quantity");
    if (!qty) errs.quantity = "Enter a quantity, for example 250000.";
    else if (!/^\d+$/.test(qty) || Number(qty) <= 0) errs.quantity = "Use a whole number above zero, with no commas or units.";
    if (!U.showErrors(f, errs)) return;
    const date = U.val(f, "date"), metric = U.val(f, "line");
    LL.usageSeq = (LL.usageSeq || 0) + 1;
    const ev = A.ev.usage(date, { event_id: `UI-${String(LL.state.seq + 1).padStart(4, "0")}`, contract: id, metric, quantity: Number(qty) });
    LL.lastUsage = { contract: id, ev };
    LL.commit({
      events: [{ ev }],
      msg: () => `Recorded ${Number(qty).toLocaleString("en-US")} ${metric} on ${id} (${ev.event_id}). It will be billed when ${A.monthName(A.monthOf(date))} closes.`,
      toastAction: { label: "Send same event again", run: () => LL.act.resendUsage() },
    });
  };
  LL.act.resendUsage = function () {
    if (!LL.lastUsage) return;
    const ev = JSON.parse(JSON.stringify(LL.lastUsage.ev)); ev.date = LL.lastUsage.ev.date;
    LL.commit({ events: [{ ev, label: `Resent usage ${ev.event_id} (duplicate)` }], msg: () => `Sent ${ev.event_id} again, on purpose, to test the duplicate check.` });
  };
  LL.forms.creditApprove = function (f) {
    const errs = {}; U.required(f, errs, "approved_by", "Enter who approved this release.");
    if (!U.showErrors(f, errs)) return;
    const c = f.dataset.contract, who = U.val(f, "approved_by");
    LL.commit({ events: [{ ev: A.ev.creditApprove(LL.M.today, { contract: c, approved_by: who }) }], msg: () => `Credit hold on ${c} released by ${who}. Billing starts from the next billing date.` });
  };
})();
