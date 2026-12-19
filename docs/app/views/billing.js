// Usage billing: trials, card customers, marketplaces, plan changes and alerts (DESIGN section 14).
(function () {
  "use strict";
  const LL = window.LL, A = LL.A, esc = LL.esc, U = LL.ui;

  const METHOD = { card: "Card", marketplace: "Marketplace", invoice: "Invoice" };
  const CARD_EVENTS = ["threshold invoice", "card charged", "card charged on retry", "charge failed", "suspended", "reinstated", "backup card charged", "marketplace billing failed"];
  const newestFirst = (rows) => rows.slice().sort((a, b) => (a.date < b.date ? 1 : a.date > b.date ? -1 : 0));
  const section = (title, note, inner) =>
    `<section class="section"><div class="section__head"><h2 class="section__title">${esc(title)}</h2><span class="section__note">${esc(note)}</span></div><div class="surface surface--flush">${inner}</div></section>`;
  const custLink = (M, id) => (M.custById[id] ? `<a class="row-link" href="#/customers/${esc(id)}">${esc(M.custName(id))}</a>` : esc(id.replace(/^marketplace:/, "") + " Marketplace"));
  const amt = (v) => A.money(A.cents(v));

  LL.views.billing = {
    page(M) {
      const T = M.T, ev = T.billing_events || [], alerts = T.alerts || [], promo = T.promo_ledger || [];
      const consumption = M.customers.filter((c) => c.payment_method === "card" || c.payment_method === "marketplace" || M.scenario.contracts.some((k) => k.customer === c.id && k.lines.some((l) => l.kind === "promo_credits")));
      const invOf = (id) => T.invoices.filter((i) => i.customer === id);
      const month = A.monthOf(M.today);
      const rows = consumption.map((c) => {
        const inv = invOf(c.id);
        const plans = M.scenario.contracts.filter((k) => k.customer === c.id).flatMap((k) => k.lines.filter((l) => l.plan).map((l) => l.plan));
        const changed = ev.filter((e) => e.customer === c.id && e.event === "plan change").map((e) => e.reference.split(" -> ")[1]);
        const plan = changed.length ? changed[changed.length - 1] : plans[0] || "";
        return {
          id: c.id, method: c.payment_method || "invoice", market: c.marketplace ? c.marketplace.name : "", plan,
          month: A.sum(inv.filter((i) => i.invoice_date.slice(0, 7) === month), (i) => A.cents(i.amount)),
          billed: A.sum(inv, (i) => A.cents(i.amount)), open: A.sum(inv, (i) => A.cents(i.open_ar)),
          alert: c.spend_alert ? A.cents(c.spend_alert) : 0,
        };
      });
      const dunning = (ev.filter((e) => e.event === "charge failed").length - ev.filter((e) => e.event === "card charged on retry").length);
      const suspended = ev.filter((e) => e.event === "suspended").length - ev.filter((e) => e.event === "reinstated").length;
      const mktOpen = A.sum(T.invoices.filter((i) => i.payer === "marketplace"), (i) => A.cents(i.open_ar));
      const feesOwed = -M.gl("AccruedMarketplaceFees");
      const short = M.exceptions.filter((e) => e.control === "C-38");

      const status = `<div class="statusline" style="margin-bottom:var(--space-4)">${dunning > 0 ? U.badge(`${dunning} card charge${dunning === 1 ? "" : "s"} in dunning`, "attention") : U.badge("No card charges in dunning", "good")}${suspended > 0 ? " " + U.badge(`${suspended} suspended`, "bad") : ""}
        <span>${rows.length} customers on consumption billing. ${A.money(mktOpen)} owed by marketplaces, with ${A.money(feesOwed)} of fees accrued against it.</span></div>`;

      const who = section("Who pays", "Card invoices are due on receipt and charged the same day. Marketplaces pay out net of their fee.", U.table([
        { label: "Customer", html: (r) => custLink(M, r.id) },
        { label: "Pays by", html: (r) => esc(METHOD[r.method] + (r.market ? ` (${r.market})` : "")) },
        { label: "Plan", html: (r) => esc(r.plan) },
        { label: "Billed this month", num: true, html: (r) => A.money(r.month) },
        { label: "Billed to date", num: true, html: (r) => A.money(r.billed) },
        { label: "Open", num: true, html: (r) => A.money(r.open) },
        { label: "Spend alert", num: true, html: (r) => (r.alert ? A.money(r.alert) : "") },
      ], rows, { emptyTitle: "No consumption customers", emptyBody: "" }));

      const card = section("Card charges and thresholds", "Invoiced when usage reaches 1,000, then 5,000, then 10,000. A failed charge has 14 days before suspension.", U.table([
        { label: "Date", cls: "nowrap", html: (e) => A.longDate(e.date) },
        { label: "Customer", html: (e) => custLink(M, e.customer) },
        { label: "What happened", html: (e) => (e.event === "charge failed" || e.event === "suspended" ? U.badge(e.event, "attention") : esc(e.event)) },
        { label: "Invoice", cls: "wrap", html: (e) => esc(e.reference) },
        { label: "Amount", num: true, html: (e) => amt(e.amount) },
        { label: "Detail", cls: "wrap", html: (e) => `<span class="muted">${esc(e.event.startsWith("card charged") ? "" : e.detail)}</span>` },
      ], newestFirst(ev.filter((e) => CARD_EVENTS.includes(e.event))), { emptyTitle: "No card activity yet", emptyBody: "" }));

      const mkt = section("Marketplace payouts", short.length ? `${short.length} payout${short.length === 1 ? "" : "s"} did not match invoices less fees (C-38). The difference stays open.` : "Each payout matched its invoices less the marketplace fee.", U.table([
        { label: "Date", cls: "nowrap", html: (e) => A.longDate(e.date) },
        { label: "Marketplace", html: (e) => esc(e.customer.replace(/^marketplace:/, "")) },
        { label: "Payout", html: (e) => esc(e.reference) },
        { label: "Cash received", num: true, html: (e) => amt(e.amount) },
        { label: "Result", html: (e) => (short.some((x) => x.reference === e.reference) ? U.badge("Short, flagged", "attention") : U.badge("Reconciled", "good")) },
        { label: "Detail", cls: "wrap", html: (e) => `<span class="muted">${esc(e.detail)}</span>` },
      ], newestFirst(ev.filter((e) => e.event === "marketplace disbursement")), { emptyTitle: "No marketplace payouts yet", emptyBody: "" }));

      const trials = section("Trial credits", "Usage covered by a free trial earns no revenue, and unused credit lapses with no breakage.", U.table([
        { label: "Date", cls: "nowrap", html: (r) => A.longDate(r.date) },
        { label: "Contract", html: (r) => esc(`${r.contract}-${r.line}`) },
        { label: "Event", html: (r) => esc(r.event) },
        { label: "Amount", num: true, html: (r) => amt(r.amount) },
        { label: "Reference", cls: "wrap", html: (r) => `<span class="muted">${esc(r.reference)}</span>` },
      ], promo, { emptyTitle: "No trials", emptyBody: "" }));

      const plans = ev.filter((e) => e.event === "plan change" || e.event === "payment method change");
      const changes = section("Plan and payer changes", "A change mid-month cuts the month: earlier days bill on the old terms.", U.table([
        { label: "Date", cls: "nowrap", html: (e) => A.longDate(e.date) },
        { label: "Customer", html: (e) => custLink(M, e.customer) },
        { label: "Change", html: (e) => esc(e.reference) },
        { label: "Detail", cls: "wrap", html: (e) => `<span class="muted">${esc(e.detail)}</span>` },
      ], newestFirst(plans), { emptyTitle: "No plan or payer changes", emptyBody: "" }));

      const al = section("Alerts", "Notifications only. They never stop usage.", U.table([
        { label: "Date", cls: "nowrap", html: (r) => A.longDate(r.date) },
        { label: "Customer", html: (r) => custLink(M, r.customer) },
        { label: "Alert", html: (r) => esc(r.alert) },
        { label: "Reached", num: true, html: (r) => `${esc(r.percent)}%` },
        { label: "Of", num: true, html: (r) => amt(r.base) },
        { label: "Amount", num: true, html: (r) => amt(r.amount) },
      ], newestFirst(alerts).slice(0, 25), { emptyTitle: "No alerts", emptyBody: "" }));

      return { title: "Usage billing", work: true, sub: "Trials, card customers, cloud marketplaces and plan changes. Rate card is illustrative.", body: status + who + card + mkt + changes + trials + al };
    },
  };
})();
