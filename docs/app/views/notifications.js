// Notifications: what the billing team would be told today (derived from the engine tables, nothing stored).
(function () {
  "use strict";
  const LL = window.LL, A = LL.A, esc = LL.esc, U = LL.ui;
  const DAY = 864e5;

  // Pure: newest first, only items dated on or before today, capped at 50.
  LL.notifications = function (M) {
    const T = M.T || {}, ev = T.billing_events || [], alerts = T.alerts || [], payg = T.payg || [], today = M.today;
    const out = [];
    const who = (id) => (M.custById && M.custById[id] ? M.custName(id) : String(id || "").replace(/^marketplace:/, "") + " Marketplace");
    const real = (id) => !!(M.custById && M.custById[id]);
    const add = (date, kind, customer, title, detail, href) => { if (date && date <= today) out.push({ date, kind, customer, title, detail, href: href || "#/billing" }); };
    const money = (v) => A.money(A.cents(v));

    // act: card charges that failed and have not been retried successfully
    ev.filter((e) => e.event === "charge failed").forEach((f) => {
      const retried = ev.some((e) => e.event === "card charged on retry" && e.reference === f.reference && e.date >= f.date);
      if (retried) return;
      const lastDay = A.addDays(f.date, 15);
      add(f.date, "act", f.customer, `Card charge failed for ${who(f.customer)}`, `Invoice ${f.reference}, ${money(f.amount)}. Suspends on ${A.longDate(lastDay)} if it is not paid.`);
    });
    // act: suspended and not yet reinstated
    ev.filter((e) => e.event === "suspended").forEach((s) => {
      if (ev.some((e) => e.event === "reinstated" && e.customer === s.customer && e.date >= s.date)) return;
      add(s.date, "act", s.customer, `${who(s.customer)} is suspended`, `Usage is refused until the charge is paid.${s.reference ? " Invoice " + s.reference + "." : ""}`);
    });
    // act: short marketplace payouts
    (M.caught || []).filter((e) => e.control === "C-38").forEach((e) => {
      const payout = (M.T.billing_events || []).find((r) => r.event === "marketplace disbursement" && r.reference === e.reference);
      add(e.date, "act", payout ? payout.customer : "", "Marketplace payout came in short", `${e.reference}. ${e.detail}`);
    });

    // act: usage that would be lost between the product and the invoice
    (T.meter_exceptions || []).filter((r) => r.status === "open" && !A.launchHold(r)).forEach((r) => {
      const c = LL.meterOwner(M, r);
      add(r.found, "act", c || "", `${LL.meterKind[r.kind]}: ${c ? who(c) : r.service}`, `${r.value ? money(r.value) + ". " : ""}${r.detail}`, "#/metering");
    });

    // act: usage invoices the pre-bill review is holding
    A.drafts(M).forEach((r) => add(r.drafted_on, "act", r.customer, `Invoice held for review: ${who(r.customer)}`, `${r.draft}, ${money(r.amount)}. ${r.detail}.`, "#/billing/run"));

    // watch: card customers close to their payment threshold
    payg.forEach((r) => {
      if (r.suspended === "true") return;
      const used = A.cents(r.uninvoiced), cap = A.cents(r.threshold);
      if (cap > 0 && used * 4 >= cap * 3) add(today, "watch", r.customer, `${who(r.customer)} is near its threshold`, `${who(r.customer)} is at ${A.money(used)} of a ${A.money(cap)} threshold. A threshold invoice goes out when it reaches the line.`);
    });
    // watch and info: alerts
    alerts.forEach((a) => {
      const pct = Number(a.percent), name = who(a.customer);
      const detail = `${A.money(A.cents(a.amount))} of ${A.money(A.cents(a.base))}.`;
      const credits = a.alert === "trial credits" || a.alert === "committed credits";
      const watch = credits ? pct >= 90 : a.alert === "spend" && pct >= 90;
      add(a.date, watch ? "watch" : "info", a.customer, `${name} reached ${pct}% of ${a.alert === "spend" ? "its spend alert" : "its " + a.alert}`, detail);
    });
    // info: threshold invoices, plan and payment method changes
    ev.forEach((e) => {
      if (e.event === "threshold invoice") add(e.date, "info", e.customer, `Threshold invoice for ${who(e.customer)}`, `Invoice ${e.reference}, ${money(e.amount)}, charged to the card.`);
      else if (e.event === "plan change") add(e.date, "info", e.customer, `Plan change for ${who(e.customer)}`, e.reference);
      else if (e.event === "payment method change") add(e.date, "info", e.customer, `Payment method change for ${who(e.customer)}`, e.reference);
    });

    out.sort((a, b) => (a.date < b.date ? 1 : a.date > b.date ? -1 : 0));
    return out.slice(0, 50);
  };

  const group = (M, title, note, rows) => {
    const link = (r) => (M.custById && M.custById[r.customer] ? `<a class="row-link" href="#/customers/${esc(r.customer)}">${esc(M.custName(r.customer))}</a>` : esc(r.customer ? String(r.customer).replace(/^marketplace:/, "") : ""));
    const table = U.table([
      { label: "Date", cls: "nowrap", html: (r) => A.longDate(r.date) },
      { label: "Customer", html: link },
      { label: "What", cls: "wrap", html: (r) => `<a class="row-link" href="${esc(r.href)}">${esc(r.title)}</a>` },
      { label: "Detail", cls: "wrap", html: (r) => `<span class="muted">${esc(r.detail)}</span>` },
    ], rows, { emptyTitle: "Nothing here", emptyBody: note });
    return `<section class="section"><div class="section__head"><h2 class="section__title">${esc(title)}</h2><span class="section__note">${esc(note)}</span></div><div class="surface surface--flush">${table}</div></section>`;
  };

  LL.views.notifications = {
    page(M) {
      const list = LL.notifications(M);
      const by = (k) => list.filter((n) => n.kind === k);
      const act = by("act"), watch = by("watch"), info = by("info");
      const status = `<div class="statusline" style="margin-bottom:var(--space-4)">${act.length ? U.badge(`${act.length} need${act.length === 1 ? "s" : ""} action`, "attention") : U.badge("Nothing needs action", "good")}
        <span>${watch.length} to watch, ${info.length} for information.</span></div>`;
      return {
        title: "Notifications", work: true, sub: "What the billing team would be told today.",
        body: status + group(M, "Needs action", "Failed charges, suspensions, short payouts, held invoices and usage that has not reached billing.", act) + group(M, "Watch", "Close to a threshold or an alert line.", watch) + group(M, "For information", "Invoices, plan changes and early alerts.", info),
      };
    },
  };
})();
