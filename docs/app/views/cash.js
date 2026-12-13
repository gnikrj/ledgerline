// Cash application: unapplied payments, the AI review queue, and recording a payment.
(function () {
  "use strict";
  const LL = window.LL, A = LL.A, esc = LL.esc, U = LL.ui;

  const openInvoicesOf = (M, cust) => M.T.invoices.filter((i) => i.customer === cust && A.cents(i.open_ar) > 0);
  const pill = (p) => (p.status === "applied" ? U.badge("Applied", "good") : p.status === "rejected-duplicate" ? U.badge("Rejected duplicate", "bad") : U.badge(p.status === "unapplied" ? "Unapplied" : "Partly applied", "attention"));

  LL.views.cash = {
    page(M, route) {
      const tab = route.a || "unapplied";
      const tabs = [["unapplied", "Unapplied payments", M.unappliedPayments.length], ["review", "AI review queue", M.aiPending.length], ["record", "Record a payment", 0]];
      const nav = `<nav class="tabs" aria-label="Cash application">${tabs.map(([k, l, n]) => `<a class="tabs__tab" href="#/cash/${k}"${tab === k ? ' aria-current="page"' : ""}>${esc(l)}${n ? ` <span class="nav__count">${n}</span>` : ""}</a>`).join("")}</nav>`;
      let body;
      if (tab === "review") body = reviewTab(M);
      else if (tab === "record") body = recordTab(M);
      else body = unappliedTab(M) + (LL.anBlocks ? LL.anBlocks.application(M) : "");
      return { title: "Cash application", crumbs: [["Cash application", "#/cash"], [tabs.find((t) => t[0] === tab)[1]]], work: true, sub: "Get every dollar received onto the invoice it pays.", body: nav + body,
        bind(root) { if (tab === "record") bindRecord(root); } };
    },
  };

  function unappliedTab(M) {
    const rows = M.unappliedPayments;
    const t = U.table([
      { label: "Payment", html: (p) => esc(p.payment_id) }, { label: "Customer", html: (p) => esc(M.custName(p.customer)) },
      { label: "Received", cls: "nowrap", html: (p) => A.longDate(p.date) },
      { label: "Days held", num: true, html: (p) => A.dayDiff(p.date, M.today) },
      { label: "Unapplied ($)", num: true, html: (p) => A.moneyS(p.unapplied).slice(1) },
      { label: "Note", cls: "wrap", html: (p) => { const ai = M.aiPending.find((r) => r.payment_id === p.payment_id); return ai ? `AI suggested ${esc(ai.invoice)}, waiting for review` : "No remittance"; } },
      { label: "", cls: "table__actions", html: (p) => `<button class="btn btn--primary btn--small" type="button" data-act="matchForm" data-id="${esc(p.payment_id)}">Match to invoice</button>` },
    ], rows, { emptyTitle: "No unapplied cash", emptyBody: "Every payment received is applied to an invoice." });
    const all = M.payments.slice().reverse();
    return `<div class="surface surface--flush">${t}</div>
      <section class="section"><div class="section__head"><h2 class="section__title">All payments</h2><span class="section__note">Newest first</span></div><div class="surface surface--flush">${U.table([
        { label: "Payment", html: (p) => esc(p.payment_id) }, { label: "Customer", html: (p) => esc(M.custName(p.customer)) }, { label: "Received", cls: "nowrap", html: (p) => A.longDate(p.date) },
        { label: "Amount ($)", num: true, html: (p) => A.moneyS(p.amount).slice(1) }, { label: "Applied ($)", num: true, html: (p) => A.moneyS(p.applied).slice(1) },
        { label: "Unapplied ($)", num: true, html: (p) => A.moneyS(p.unapplied).slice(1) }, { label: "Remittance", cls: "wrap", html: (p) => esc(p.remittance.split(" ").join(", ")) },
        { label: "Status", html: pill },
      ], all)}</div></section>`;
  }

  LL.act.matchForm = function (el) {
    const id = el.dataset.id;
    const M = LL.M, p = M.payments.find((x) => x.payment_id === id);
    const invs = openInvoicesOf(M, p.customer);
    U.openDrawer({
      crumbs: [["Cash application", "#/cash/unapplied"], [id]], title: "Match " + id + " to an invoice",
      render: () => `<p class="muted">${A.moneyS(p.unapplied)} unapplied from ${esc(M.custName(p.customer))}, received ${A.longDate(p.date)}.</p>
        ${invs.length ? `<form data-form="match" data-payment="${esc(id)}" class="section" novalidate>${U.field({ name: "invoice", label: "Open invoice", html: U.select("invoice", [{ v: "", l: "Choose an invoice" }].concat(invs.map((i) => ({ v: i.invoice, l: `${i.invoice}, ${A.moneyS(i.open_ar)} open, due ${A.longDate(i.due_date)}` }))), ""), hint: "Only this customer's open invoices are listed." })}
          <div class="form-actions"><button class="btn btn--primary" type="submit">Match payment</button><button class="btn btn--secondary" type="button" data-act="closeDrawer">Cancel</button></div></form>` : U.empty("No open invoices", "This customer has nothing open to match. Leave the cash unapplied, or check the customer.")}`,
    });
  };
  LL.forms.match = function (f) {
    const errs = {}; U.required(f, errs, "invoice", "Choose the invoice this payment pays.");
    if (!U.showErrors(f, errs)) return;
    const pid = f.dataset.payment, inv = U.val(f, "invoice");
    U.closeDrawer();
    LL.commit({ events: [{ ev: A.ev.match(LL.M.today, { payment_id: pid, invoice: inv }) }], msg: (b, a) => { const p = a.payments.find((x) => x.payment_id === pid); return `Matched ${pid} to ${inv}. ${A.moneyS(p.applied)} applied, ${A.moneyS(p.unapplied)} still unapplied.`; } });
  };

  // ---- AI review ----
  function reviewTab(M) {
    const pol = LL.DATA.policy, author = (pol.change_log || []).map((c) => c.changed_by);
    const pending = M.aiPending, done = M.ai.filter((r) => !pending.includes(r));
    const rows = pending.map((r) => `<tr><td>${esc(r.payment_id)}</td><td>${esc(r.invoice)}</td><td class="num">${A.moneyS(r.amount).slice(1)}</td><td class="num">${Math.round(Number(r.confidence) * 100)}%</td>
      <td class="wrap">${esc(r.rationale)}</td><td class="wrap"><b>Why it needs a person:</b> ${esc(r.failed_rules)}</td>
      <td class="table__actions"><button class="btn btn--primary btn--small" type="button" data-act="review" data-d="approve" data-p="${esc(r.payment_id)}" data-i="${esc(r.invoice)}">Approve match</button> <button class="btn btn--quiet btn--small" type="button" data-act="review" data-d="reject" data-p="${esc(r.payment_id)}" data-i="${esc(r.invoice)}">Reject match</button></td></tr>`).join("");
    return `<div class="surface" style="margin-bottom:var(--space-4)"><form data-form="noop" novalidate>${U.field({ name: "reviewer", label: "Reviewing as", hint: `The policy was last changed by ${esc(author.join(", "))}. Using that name as reviewer lets you see control C-17 refuse the review.`, html: `<input class="input" id="f-reviewer" name="reviewer" value="${esc(LL.reviewer || "")}" placeholder="Your name" data-change="setReviewer" autocomplete="off">` })}</form></div>
      <div class="surface surface--flush">${pending.length ? `<div class="table-wrap"><table class="table"><thead><tr><th scope="col">Payment</th><th scope="col">Invoice</th><th scope="col" class="num">Amount ($)</th><th scope="col" class="num">Confidence</th><th scope="col">AI rationale</th><th scope="col">Routing</th><th scope="col"></th></tr></thead><tbody>${rows}</tbody></table></div>` : U.empty("The queue is empty", "Every AI suggestion was either applied inside policy or has been reviewed.")}</div>
      <section class="section"><div class="section__head"><h2 class="section__title">Decided</h2><span class="section__note">Policy ${esc(M.summary.policy_version)}: at least ${Math.round(Number(pol.min_confidence) * 100)}% confidence, ${A.moneyS(pol.max_auto_amount)} or less, exact tie, same customer</span></div><div class="surface surface--flush">${U.table([
        { label: "Date", cls: "nowrap", html: (r) => A.longDate(r.date) }, { label: "Payment", html: (r) => esc(r.payment_id) }, { label: "Invoice", html: (r) => esc(r.invoice) },
        { label: "Amount ($)", num: true, html: (r) => A.moneyS(r.amount).slice(1) }, { label: "Confidence", num: true, html: (r) => Math.round(Number(r.confidence) * 100) + "%" },
        { label: "Gate", html: (r) => (r.gate_decision === "auto" ? U.badge("Auto-applied", "good") : U.badge("Reviewed")) }, { label: "Outcome", cls: "wrap", html: (r) => esc(r.outcome) },
      ], done, { emptyTitle: "No decisions yet" })}</div></section>`;
  }
  LL.act.setReviewer = (el) => { LL.reviewer = el.value; };
  LL.forms.noop = () => {};
  LL.act.review = function (el) {
    const input = document.getElementById("f-reviewer"), name = (input ? input.value : LL.reviewer || "").trim();
    const form = input && input.form;
    if (!name) { if (form) U.showErrors(form, { reviewer: "Enter your name first, so the decision is on the record." }); return; }
    if (form) U.showErrors(form, {});
    LL.reviewer = name;
    const d = el.dataset.d, pid = el.dataset.p, inv = el.dataset.i;
    LL.commit({ events: [{ ev: A.ev.review(LL.M.today, { payment_id: pid, invoice: inv, decision: d, reviewer: name }) }],
      msg: (b, a) => { const row = a.ai.find((r) => r.payment_id === pid && r.invoice === inv); return `${d === "approve" ? "Approve" : "Reject"} recorded for ${pid}. ${row ? row.outcome.charAt(0).toUpperCase() + row.outcome.slice(1) + "." : ""}`; } });
  };

  // ---- record a payment ----
  function recordTab(M) {
    const ids = M.payments.map((p) => p.payment_id);
    const id = A.nextPaymentId(ids.concat(LL.state.user.filter((u) => u.ev.type === "payment").map((u) => u.ev.payment_id)));
    const first = M.customers[0].id;
    return `<div class="surface" style="max-width:640px"><form data-form="payment" novalidate>
      <div class="steps">Step 1 of 2: Who paid, and how much</div>
      <div class="field-row">${U.field({ name: "customer", label: "Customer", html: U.select("customer", M.customers.map((c) => ({ v: c.id, l: c.name })), first) })}
      ${U.field({ name: "amount", label: "Amount ($)", html: U.input("amount", { inputmode: "decimal", placeholder: "5,000.00" }) })}</div>
      <div class="steps" style="margin-top:var(--space-5)">Step 2 of 2: What it pays</div>
      ${U.field({ name: "remit", label: "Invoices named on the remittance", optional: true, hint: "Leave empty if the customer sent no remittance. The cash will wait in unapplied.", html: `<div class="checklist" id="remit-list"></div>` })}
      ${U.field({ name: "reason", label: "Short-pay reason", optional: true, hint: "If the amount is less than the invoices named, the shortfall moves to deductions with this reason.", html: U.input("reason", { placeholder: "e.g. Credit for the Feb outage" }) })}
      ${U.field({ name: "payment_id", label: "Payment ID", hint: "Made up for you. Change it to an ID already used to see the duplicate check catch it.", html: U.input("payment_id", { value: id }) })}
      <div class="form-actions"><button class="btn btn--primary" type="submit">Record payment</button><a class="btn btn--secondary" href="#/cash/unapplied">Cancel</a></div></form></div>`;
  }
  function paintRemit(root) {
    const M = LL.M, sel = root.querySelector("#f-customer"), list = root.querySelector("#remit-list");
    const invs = openInvoicesOf(M, sel.value);
    list.innerHTML = invs.length ? invs.map((i) => `<label><input type="checkbox" name="remit" value="${esc(i.invoice)}"> <span>${esc(i.invoice)}, ${A.moneyS(i.open_ar)} open</span></label>`).join("") : `<label class="muted">No open invoices for this customer.</label>`;
  }
  function bindRecord(root) {
    paintRemit(root);
    root.querySelector("#f-customer").onchange = () => paintRemit(root);
    const a = root.querySelector("#f-amount"); if (a && !a.value) a.focus();
  }
  LL.forms.payment = function (f) {
    const errs = {}, M = LL.M;
    const amt = A.parseMoney(U.val(f, "amount")); if (!amt.ok) errs.amount = amt.msg;
    U.required(f, errs, "payment_id", "Enter a payment ID, for example P-1012.");
    if (!U.showErrors(f, errs)) return;
    const remittance = Array.from(f.querySelectorAll("input[name=remit]:checked")).map((x) => x.value);
    const ev = A.ev.payment(M.today, { payment_id: U.val(f, "payment_id"), customer: U.val(f, "customer"), amount: amt.value, remittance, reason: U.val(f, "reason") });
    LL.commit({ events: [{ ev }], msg: (b, a) => {
      const rows = a.payments.filter((p) => p.payment_id === ev.payment_id), p = rows[rows.length - 1];
      if (rows.length > 1 && p.status === "rejected-duplicate") return `${ev.payment_id} was not posted a second time.`;
      return `Payment ${ev.payment_id} recorded: ${A.moneyS(ev.amount)} from ${a.custName(ev.customer)}. ${A.moneyS(p.applied)} applied, ${A.moneyS(p.unapplied)} unapplied.`;
    }, done: (ok) => { if (ok) LL.go("cash/unapplied"); } });
  };
})();
