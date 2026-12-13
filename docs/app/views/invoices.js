// Invoices and aging: a work screen. Filter by bucket and customer; click an invoice for its lineage.
(function () {
  "use strict";
  const LL = window.LL, A = LL.A, esc = LL.esc, U = LL.ui;
  const F = () => (LL.filters.inv = LL.filters.inv || { bucket: "", customer: "", q: "", paid: false });
  const BUCKETS = ["Current", "1-30", "31-60", "61-90", "90+"];

  LL.invoiceRows = function (M) {
    const age = Object.fromEntries(M.aging.map((r) => [r.invoice, r]));
    return M.T.invoices.map((i) => {
      const a = age[i.invoice];
      const open = A.cents(i.open_ar), ded = A.cents(i.open_deduction);
      return { ...i, openC: open, dedC: ded, dpd: a ? Number(a.days_past_due) : null, bucket: a ? a.bucket : ded > 0 ? "Deduction" : "Paid", disputed: a && a.disputed === "true" };
    });
  };

  LL.views.invoices = {
    page(M, route) {
      const f = F();
      if (route.q && route.q.bucket !== undefined) { f.bucket = route.q.bucket; f.paid = false; history.replaceState(null, "", "#/invoices"); }
      const all = LL.invoiceRows(M);
      const q = (f.q || "").toLowerCase();
      const rows = all.filter((r) => (f.paid || r.openC > 0 || r.dedC > 0) && (!f.bucket || r.bucket === f.bucket) && (!f.customer || r.customer === f.customer) && (!q || (r.invoice + " " + M.custName(r.customer)).toLowerCase().includes(q)))
        .sort((a, b) => (b.dpd == null ? -999 : b.dpd) - (a.dpd == null ? -999 : a.dpd));
      const chips = [];
      if (f.bucket) chips.push(`<button type="button" class="chip chip--removable" data-act="clearFilter" data-k="bucket" aria-label="Remove filter: ${esc(f.bucket)}">Bucket: ${esc(f.bucket === "Current" ? "Current" : f.bucket)}</button>`);
      if (f.customer) chips.push(`<button type="button" class="chip chip--removable" data-act="clearFilter" data-k="customer" aria-label="Remove filter: ${esc(M.custName(f.customer))}">${esc(M.custName(f.customer))}</button>`);
      const open = A.sum(rows, (r) => r.openC);
      const body = `
        <div class="filters">
          <label class="sr-only" for="f-iq">Search invoices</label><input class="input" id="f-iq" data-change="invFilter" data-k="q" placeholder="Search invoice or customer" value="${esc(f.q)}">
          <label class="sr-only" for="f-ic">Customer</label><select class="select" id="f-ic" data-onchange="invFilter" data-k="customer"><option value="">All customers</option>${M.customers.map((c) => `<option value="${esc(c.id)}"${f.customer === c.id ? " selected" : ""}>${esc(c.name)}</option>`).join("")}</select>
          <label class="sr-only" for="f-ib">Aging bucket</label><select class="select" id="f-ib" data-onchange="invFilter" data-k="bucket"><option value="">All buckets</option>${BUCKETS.concat(["Deduction", "Paid"]).map((b) => `<option value="${b}"${f.bucket === b ? " selected" : ""}>${b === "Current" ? "Current" : /^\d/.test(b) ? b + " days" : b}</option>`).join("")}</select>
          <label class="chip" style="gap:var(--space-2)"><input type="checkbox" data-onchange="invFilter" data-k="paid" ${f.paid ? "checked" : ""}> Include paid</label>
        </div>
        ${chips.length ? `<div class="chips" aria-label="Active filters">${chips.join("")}</div>` : ""}
        <div class="surface surface--flush">${U.table([
          { label: "Invoice", html: (r) => `<button type="button" class="link-btn" data-act="openInvoice" data-id="${esc(r.invoice)}">${esc(r.invoice)}</button>` },
          { label: "Customer", html: (r) => esc(M.custName(r.customer)) },
          { label: "Dated", cls: "nowrap", html: (r) => A.longDate(r.invoice_date) }, { label: "Due", cls: "nowrap", html: (r) => A.longDate(r.due_date) },
          { label: "Amount ($)", num: true, html: (r) => A.moneyS(r.amount).slice(1) }, { label: "Open ($)", num: true, html: (r) => A.moneyS(r.open_ar).slice(1) },
          { label: "Deduction ($)", num: true, html: (r) => A.moneyS(r.open_deduction).slice(1) },
          { label: "Days past due", num: true, html: (r) => (r.dpd == null ? "" : r.dpd > 0 ? (r.dpd > 30 ? `<span class="is-attention">${r.dpd}</span>` : r.dpd) : "0") },
          { label: "Status", html: (r) => (r.disputed ? U.badge("Disputed", "attention") : r.bucket === "Paid" ? U.badge("Paid", "good") : r.bucket === "Deduction" ? U.badge("Deduction", "attention") : U.badge(r.bucket === "Current" ? "Current" : r.bucket + " days", r.dpd > 30 ? "attention" : "")) },
        ], rows, { emptyTitle: "No invoices match these filters", emptyBody: "Remove a filter above, or include paid invoices.", rowClass: (r) => (r.dpd > 30 ? "is-attention" : "") })}</div>
        <p class="section__note" style="margin-top:var(--space-3)">${rows.length} invoice${rows.length === 1 ? "" : "s"}. Open AR in view: ${A.money(open)}.</p>`;
      return { title: "Invoices and aging", work: true, sub: `Oldest first. Click an invoice to see where it came from and where the cash went.`, body };
    },
  };

  LL.act.invFilter = function (el) {
    const f = F(), k = el.dataset.k;
    f[k] = el.type === "checkbox" ? el.checked : el.value; LL.render();
  };
  LL.act.clearFilter = function (el) { F()[el.dataset.k] = ""; LL.render(); };

  // ---- invoice drawer ----
  function invoiceBody(id) {
    const M = LL.M, i = M.invById[id];
    if (!i) return U.empty("That invoice is gone", "Undoing an action can remove an invoice.");
    const row = LL.invoiceRows(M).find((r) => r.invoice === id);
    const L = A.lineage(M, id);
    const settled = A.cents(i.amount) - A.cents(i.open_ar) - A.cents(i.open_deduction);
    const actions = (row.openC > 0 || row.dedC > 0) ? `<div class="btn-row"><button class="btn btn--primary btn--small" type="button" data-act="draftEmail" data-id="${esc(id)}">Draft reminder email</button><button class="btn btn--quiet btn--small" type="button" data-act="openDisputeForm" data-id="${esc(id)}">Open dispute</button><button class="btn btn--quiet btn--small" type="button" data-act="resolveForm" data-id="${esc(id)}">Resolve dispute</button><button class="btn btn--quiet btn--small" type="button" data-act="writeOffForm" data-id="${esc(id)}">Write off</button></div>` : "";
    return `
      <dl class="defs"><dt>Customer</dt><dd><a href="#/customers/${esc(i.customer)}" data-close-drawer>${esc(M.custName(i.customer))}</a></dd>
        <dt>Contract and line</dt><dd><a href="#/contracts/${esc(i.contract)}" data-close-drawer>${esc(i.contract)}</a>, ${esc(i.line)} (${esc(i.source)})</dd>
        <dt>Dated / due</dt><dd>${A.longDate(i.invoice_date)} / ${A.longDate(i.due_date)}</dd>
        <dt>Amount</dt><dd>${A.moneyS(i.amount)}${A.cents(i.prepaid_credit_applied) ? ` (after ${A.moneyS(i.prepaid_credit_applied)} of prepaid credits)` : ""}</dd>
        <dt>Open AR</dt><dd>${A.moneyS(i.open_ar)}</dd><dt>In deductions</dt><dd>${A.moneyS(i.open_deduction)}</dd>
        <dt>Settled</dt><dd>${A.money(settled)}${A.cents(i.credited) ? `, of which ${A.moneyS(i.credited)} credited` : ""}${A.cents(i.written_off) ? `, ${A.moneyS(i.written_off)} written off` : ""}</dd></dl>
      <div style="margin-top:var(--space-4)">${actions}</div>
      <h3>Payments applied</h3>${L.payments.length ? U.table([
        { label: "Payment", html: (p) => esc(p.payment_id) }, { label: "Received", html: (p) => A.longDate(p.date) }, { label: "Amount ($)", num: true, html: (p) => A.moneyS(p.amount).slice(1) }, { label: "How", cls: "wrap", html: (p) => esc(p.how) },
      ], L.payments) : `<p class="muted">No cash has been applied to this invoice.</p>`}
      <h3>Credits</h3>${L.credits.length ? L.credits.map((c) => `<p>${esc(c.memo)} on ${A.longDate(c.date)}</p>`).join("") : `<p class="muted">No credit memos.</p>`}
      <h3>Journal entries</h3>${L.entries.length ? U.table([
        { label: "#", html: (e) => e.id }, { label: "Date", cls: "nowrap", html: (e) => A.longDate(e.date) }, { label: "Entry", cls: "wrap", html: (e) => `<b>${esc(e.memo)}</b><br>` + e.lines.map((l) => `<span class="muted">${l.debit ? "Dr" : "Cr"} ${esc(l.account)} ${A.moneyS(l.debit || l.credit)}</span>`).join("<br>") },
      ], L.entries) : `<p class="muted">No journal entries mention this invoice.</p>`}`;
  }
  LL.act.openInvoice = function (el) {
    const id = el.dataset.id;
    U.openDrawer({ crumbs: [["Invoices", "#/invoices"], [id]], title: id, refresh: true, render: () => invoiceBody(id) });
  };
})();
