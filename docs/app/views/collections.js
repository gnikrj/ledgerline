// Collections worklist: what to chase first, what to do, and the actions to do it.
(function () {
  "use strict";
  const LL = window.LL, A = LL.A, esc = LL.esc, U = LL.ui;

  function worklist(M) {
    const rows = [];
    for (const r of LL.invoiceRows(M)) {
      const amt = r.openC > 0 ? r.openC : r.dedC;
      if (!(amt > 0)) continue;
      const dpd = A.dayDiff(r.due_date, M.today);
      if (dpd <= 0 && !r.disputed && !(r.dedC > 0)) continue;
      let action;
      if (r.disputed) action = "Work the dispute";
      else if (r.openC === 0 && r.dedC > 0) action = "Work the deduction: collect it or credit it";
      else if (dpd <= 30) action = "Send a reminder email";
      else if (dpd <= 60) action = "Call the AP contact";
      else action = "Escalate to the account owner";
      rows.push({ ...r, amt, dpd, action, score: Math.max(dpd, 1) * amt });
    }
    return rows.sort((a, b) => b.score - a.score);
  }

  LL.views.collections = {
    page(M) {
      const rows = worklist(M);
      const total = A.sum(rows, (r) => r.amt);
      const body = `<div class="surface surface--flush">${U.table([
        { label: "Invoice", html: (r) => `<button type="button" class="link-btn" data-act="openInvoice" data-id="${esc(r.invoice)}">${esc(r.invoice)}</button>` },
        { label: "Customer", html: (r) => `<a class="row-link" href="#/customers/${esc(r.customer)}">${esc(M.custName(r.customer))}</a>` },
        { label: "Days past due", num: true, html: (r) => (r.dpd > 30 ? `<span class="is-attention">${r.dpd}</span>` : Math.max(r.dpd, 0)) },
        { label: "Owed ($)", num: true, html: (r) => A.money(r.amt).slice(1) },
        { label: "Next action", cls: "wrap", html: (r) => `${r.disputed ? U.badge("Disputed", "attention") + " " : ""}${esc(r.action)}` },
        { label: "Action", cls: "table__actions", html: (r) => `<button class="btn btn--primary btn--small" type="button" data-act="draftEmail" data-id="${esc(r.invoice)}">Draft email</button> <button class="btn btn--quiet btn--small" type="button" data-act="openDisputeForm" data-id="${esc(r.invoice)}">Open dispute</button> <button class="btn btn--quiet btn--small" type="button" data-act="resolveForm" data-id="${esc(r.invoice)}">Resolve dispute</button> <button class="btn btn--quiet btn--small" type="button" data-act="writeOffForm" data-id="${esc(r.invoice)}">Write off</button>` },
      ], rows, { rowClass: (r) => (r.dpd > 30 ? "is-attention" : ""), emptyTitle: "Nothing is past due", emptyBody: "Move today forward to see invoices age, or open the Invoices screen." })}</div>
      <p class="section__note" style="margin-top:var(--space-3)">Sorted by days past due times amount. Emails are drafts: this app never sends anything. Is this the best order? <a href="https://jeffreyrking.com/work/call-list/">Try others in Who should we call first?</a></p>`;
    void total;
    return { title: "Collections", work: true, sub: `${rows.length} item${rows.length === 1 ? "" : "s"}, ${A.money(total)} to chase. Biggest and oldest first.`, body };
    },
  };

  const find = (id) => LL.M.invById[id];

  LL.act.draftEmail = function (el) {
    const id = el.dataset.id;
    U.openDrawer({ crumbs: [["Collections", "#/collections"], [id]], title: "Draft reminder email", render: () => {
      const M = LL.M, inv = find(id);
      if (!inv) return U.empty("That invoice is gone", "");
      return `<div class="notice notice--attention"><b>Draft only.</b> Ledgerline never sends email. Copy this text into your own mail program if you want to use it.</div>
        <h3>Draft</h3><div class="draft" id="draft-text">${esc(A.reminderEmail(M, inv, M.today))}</div>
        <div class="form-actions"><button class="btn btn--primary" type="button" data-act="copyDraft">Copy draft</button><button class="btn btn--secondary" type="button" data-act="closeDrawer">Close</button></div>`;
    } });
  };
  LL.act.copyDraft = function () {
    const t = document.getElementById("draft-text").textContent;
    if (navigator.clipboard) navigator.clipboard.writeText(t).then(() => LL.toast("Draft copied. Nothing was sent."), () => LL.toast("Could not copy automatically. Select the text and copy it yourself."));
    else LL.toast("Could not copy automatically. Select the text and copy it yourself.");
  };

  function formDrawer(id, title, intro, formHtml) {
    U.openDrawer({ crumbs: [["Collections", "#/collections"], [id]], title, render: () => `<p class="muted">${intro}</p>${formHtml()}` });
  }
  LL.act.openDisputeForm = function (el) {
    const id = el.dataset.id;
    formDrawer(id, "Open a dispute", `Invoice ${esc(id)}. Opening a dispute holds dunning while you sort it out.`, () =>
      `<form data-form="dispute" data-invoice="${esc(id)}" class="section" novalidate>${U.field({ name: "reason", label: "Reason", hint: "Plain words are fine. The engine codes it (pricing, quantity, service quality, and so on).", html: U.input("reason", { placeholder: "e.g. Pricing differs from the quote" }) })}<div class="form-actions"><button class="btn btn--primary" type="submit">Open dispute</button><button class="btn btn--secondary" type="button" data-act="closeDrawer">Cancel</button></div></form>`);
  };
  LL.forms.dispute = function (f) {
    const errs = {}; U.required(f, errs, "reason", "Enter the reason the customer gave.");
    if (!U.showErrors(f, errs)) return;
    const inv = f.dataset.invoice, reason = U.val(f, "reason");
    U.closeDrawer();
    LL.commit({ events: [{ ev: A.ev.dispute(LL.M.today, { invoice: inv, reason }) }], msg: () => `Dispute opened on ${inv}. Reminders are on hold until it is resolved.` });
  };

  LL.act.resolveForm = function (el) {
    const id = el.dataset.id;
    formDrawer(id, "Resolve a dispute", `Invoice ${esc(id)}. Credit it if the customer is right. Collect if they are not.`, () => {
      const i = find(id), owed = i ? A.cents(i.open_ar) + A.cents(i.open_deduction) : 0;
      return `<form data-form="resolve" data-invoice="${esc(id)}" class="section" novalidate>
        ${U.field({ name: "outcome", label: "Outcome", html: U.select("outcome", [{ v: "credit", l: "Credit the customer (issue a credit memo)" }, { v: "collect", l: "Collect (the deduction goes back to AR)" }], "credit") })}
        ${U.field({ name: "amount", label: "Amount ($)", optional: true, hint: `Leave empty for everything owed (${A.money(owed)}).`, html: U.input("amount", { inputmode: "decimal" }) })}
        <div class="form-actions"><button class="btn btn--primary" type="submit">Resolve dispute</button><button class="btn btn--secondary" type="button" data-act="closeDrawer">Cancel</button></div></form>`;
    });
  };
  LL.forms.resolve = function (f) {
    const errs = {}; let amount = "";
    if (U.val(f, "amount")) { const a = A.parseMoney(U.val(f, "amount")); if (!a.ok) errs.amount = a.msg; else amount = a.value; }
    if (!U.showErrors(f, errs)) return;
    const inv = f.dataset.invoice, outcome = U.val(f, "outcome");
    U.closeDrawer();
    LL.commit({ events: [{ ev: A.ev.resolve(LL.M.today, { invoice: inv, outcome, amount }) }], msg: (b, a) => {
      const x = b.invById[inv], y = a.invById[inv];
      const credited = A.cents(y.credited) - A.cents(x.credited), back = A.cents(y.open_ar) - A.cents(x.open_ar);
      return outcome === "credit" ? `Credited ${A.money(credited)} on ${inv}.` : `${A.money(Math.max(back, 0))} moved from deductions back to open AR on ${inv}.`;
    } });
  };

  LL.act.writeOffForm = function (el) {
    const id = el.dataset.id;
    formDrawer(id, "Write off a balance", `Invoice ${esc(id)}. Two people are required: one posts, a different one approves.`, () => {
      const i = find(id), owed = i ? A.cents(i.open_ar) + A.cents(i.open_deduction) : 0;
      return `<form data-form="writeoff" data-invoice="${esc(id)}" class="section" novalidate>
        ${U.field({ name: "amount", label: "Amount ($)", hint: `Up to ${A.money(owed)}.`, html: U.input("amount", { inputmode: "decimal", value: (owed / 100).toFixed(2) }) })}
        <div class="field-row">${U.field({ name: "posted_by", label: "Posted by", html: U.input("posted_by", { placeholder: "Name" }) })}${U.field({ name: "approved_by", label: "Approved by", html: U.input("approved_by", { placeholder: "A different name" }) })}</div>
        <div class="form-actions"><button class="btn btn--primary" type="submit">Write off</button><button class="btn btn--secondary" type="button" data-act="closeDrawer">Cancel</button></div></form>`;
    });
  };
  LL.forms.writeoff = function (f) {
    const errs = {};
    const a = A.parseMoney(U.val(f, "amount")); if (!a.ok) errs.amount = a.msg;
    U.required(f, errs, "posted_by", "Enter who is posting this write-off.");
    U.required(f, errs, "approved_by", "Enter who approved it.");
    if (!U.showErrors(f, errs)) return;
    const inv = f.dataset.invoice;
    U.closeDrawer();
    LL.commit({ events: [{ ev: A.ev.writeOff(LL.M.today, { invoice: inv, amount: a.value, posted_by: U.val(f, "posted_by"), approved_by: U.val(f, "approved_by") }) }], msg: (b, x) => {
      const w = A.cents(x.invById[inv].written_off) - A.cents(b.invById[inv].written_off);
      return w > 0 ? `Wrote off ${A.money(w)} on ${inv}.` : `The write-off on ${inv} was not posted. See the message from the controls.`;
    } });
  };
})();
