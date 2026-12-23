// Overview: a story screen. Z-pattern: big numbers first, then what needs attention, then the aging story.
(function () {
  "use strict";
  const LL = window.LL, A = LL.A, esc = LL.esc, C = LL.charts;

  LL.attention = function (M) {
    const items = [];
    const today = M.today;
    if (M.aiPending.length) items.push({ title: `${M.aiPending.length} AI match${M.aiPending.length > 1 ? "es" : ""} waiting for review`, sub: `${A.money(A.sum(M.aiPending, (r) => A.cents(r.amount)))} the AI gate sent to a person`, href: "#/cash/review", go: "Review matches" });
    if (M.unappliedPayments.length) {
      const oldest = Math.max(...M.unappliedPayments.map((p) => A.dayDiff(p.date, today)));
      items.push({ title: `${M.unappliedPayments.length} unapplied payment${M.unappliedPayments.length > 1 ? "s" : ""}, ${A.money(M.unapplied)}`, sub: `Oldest held ${oldest} day${oldest === 1 ? "" : "s"}`, href: "#/cash/unapplied", go: "Match payments" });
    }
    const lost = A.usage(M);
    if (lost.toWork) items.push({ title: `${lost.toWork} metering problem${lost.toWork === 1 ? "" : "s"}${lost.unbilled ? `, ${A.money(lost.unbilled)} not being paid for` : ""}`, sub: "Usage that has not reached billing or the marketplace", href: "#/metering", go: "Work the list" });
    const over30 = M.pastDue.filter((r) => Number(r.days_past_due) > 30);
    if (over30.length) items.push({ title: `${over30.length} invoice${over30.length > 1 ? "s" : ""} more than 30 days past due`, sub: `${A.money(A.sum(over30, (r) => A.cents(r.amount)))}, oldest ${Math.max(...over30.map((r) => Number(r.days_past_due)))} days`, href: "#/collections", go: "Open work list" });
    const ded = M.T.invoices.filter((i) => A.cents(i.open_deduction) > 0), disp = M.aging.filter((r) => r.disputed === "true");
    if (ded.length || disp.length) items.push({ title: [ded.length ? `${ded.length} deduction${ded.length === 1 ? "" : "s"}` : "", disp.length ? `${disp.length} open dispute${disp.length === 1 ? "" : "s"}` : ""].filter(Boolean).join(" and ") + " to resolve", sub: `${A.money(M.deductions)} held in deductions`, href: "#/collections", go: "Resolve deductions" });
    if (M.holds.length) items.push({ title: `${M.holds.length} contract${M.holds.length > 1 ? "s" : ""} on credit hold`, sub: M.holds.map((k) => `${k.contract} ${M.custName(k.customer)}`).join(", "), href: "#/contracts/" + M.holds[0].contract, go: "Review hold" });
    const late = M.months.filter((m) => m.pastEnd);
    if (late.length) items.push({ title: `${late.map((m) => A.monthName(m.month)).join(" and ")} ended but ${late.length > 1 ? "aren't" : "isn't"} closed`, sub: "Usage is not billed and revenue is not posted until the month closes", href: "#/close", go: "Close month" });
    return items;
  };

  // ---- play the month: day by day to month end, consumption customers keep using the product, then close ----
  // Daily rate per contract and metric = that contract's usage in its latest seeded month / days in that month.
  function dailyRates() {
    const co = LL.company, rates = [];
    const consumption = new Set(co.customers.filter((c) => c.payment_method === "card" || c.payment_method === "marketplace").map((c) => c.id));
    for (const k of co.contracts.filter((x) => consumption.has(x.customer))) {
      for (const l of k.lines.filter((x) => x.metric)) {
        const ev = co.events.filter((e) => e.type === "usage" && e.contract === k.id && e.metric === l.metric);
        if (!ev.length) continue;
        const m = ev.map((e) => e.date.slice(0, 7)).sort().pop();
        const days = Number(A.monthEnd(m).slice(8, 10));
        rates.push({ contract: k.id, metric: l.metric, perDay: Math.round(A.sum(ev.filter((e) => e.date.startsWith(m)), (e) => e.quantity) / days) });
      }
    }
    return rates;
  }
  LL.play = { on: false };
  LL.act.playMonth = function () {
    if (LL.play.on) { LL.play.on = false; return; }
    const start = LL.M, m = A.monthOf(start.today);
    const end = A.monthEnd(m) === start.today ? A.monthEnd(A.nextMonth(m)) : A.monthEnd(m);
    const rates = dailyRates();
    const before = { inv: start.T.invoices.length, caught: start.caught.length, alerts: (start.T.alerts || []).length };
    LL.play = { on: true, end };
    const finish = () => {
      LL.play.on = false;
      const M = LL.M, next = M.nextToClose;
      const wrap = (extra) => {
        const after = LL.M, n = after.T.invoices.length - before.inv, a = (after.T.alerts || []).length - before.alerts, c = after.caught.length - before.caught;
        LL.toast(`Played to ${A.longDate(after.today)}: ${n} invoice${n === 1 ? "" : "s"} went out, ${a} alert${a === 1 ? "" : "s"}, ${c} potential defect${c === 1 ? "" : "s"} caught.${extra || ""}`, { sticky: true });
        LL.render();
      };
      if (M.today === end && next && next.status === "ready") {
        LL.commit({ events: [{ ev: A.ev.close(M.today, { period: next.month }) }], msg: (b, a) => A.closeSummary(b, a, next.month).text, done: () => wrap(` ${A.monthName(next.month)} is closed.`) });
      } else wrap();
    };
    const step = () => {
      const M = LL.M;
      if (!LL.play.on || M.today >= end) return finish();
      const day = A.addDays(M.today, 1);
      const events = rates.map((r, i) => ({ ev: A.ev.usage(day, { event_id: `PLAY-${day}-${i}`, contract: r.contract, metric: r.metric, quantity: r.perDay }), label: `Played: usage on ${r.contract}` }));
      LL.commit({ events, today: day, done: (ok) => (ok ? setTimeout(step, 180) : finish()) });
    };
    LL.render();
    step();
  };

  function todayPlane(M, att) {
    const next = M.nextToClose, playing = LL.play && LL.play.on;
    const close = next ? (next.status === "ready" ? `${A.monthName(next.month)} is ready to close.` : `${A.monthName(next.month)} closes ${A.longDate(next.end)}.`) : "";
    return `<section class="today-plane" aria-label="Today">
      <div class="today-plane__text"><span class="today-plane__label">Today</span><span class="today-plane__date">${esc(A.longDate(M.today))}</span>
        <span class="today-plane__note">${att.length ? `${att.length} thing${att.length === 1 ? "" : "s"} need${att.length === 1 ? "s" : ""} attention.` : "Nothing needs attention."} ${esc(close)}</span></div>
      <div class="today-plane__act"><button class="btn btn--primary" type="button" data-act="playMonth" aria-pressed="${playing ? "true" : "false"}">${playing ? "Stop" : "Play the month"}</button>
        <span class="today-plane__hint">${playing ? "Running day by day to month end." : "Runs day by day to month end while customers keep using the product, then closes the month."}</span></div>
    </section>`;
  }

  LL.act.toCycle = () => { LL.go("analytics"); setTimeout(() => { const s = document.getElementById("cycle-throughput"); if (s) s.open = true; if (s) s.scrollIntoView({ block: "start" }); }, 80); };

  LL.views.overview = {
    page(M) {
      const today = M.today;
      const H = C.history(today);
      const prior = H.find((h) => h.d === C.priorMonthEnd(today));
      const ser = (k) => H.filter((h) => h[k] != null).map((h) => ({ d: h.d, v: h[k] }));
      const money0 = A.money0;
      const cmpMoney = (k, bad) => C.compare(M[k === "openAR" ? "openAR" : k], prior && prior[k], prior && prior.d, (v) => C.short(v), bad);
      const dsoNow = M.dso, dsoSer = ser("dso");
      const dsoCmp = prior && prior.dso != null && dsoNow != null ? C.compare(dsoNow, prior.dso, prior.d, (v) => v.toFixed(1) + " days", "up") : { text: "No earlier month to compare", bad: false };

      // last month's results: December is open until it closes, so the Overview reports the last full month
      const prevM = (m) => { const [y, mo] = m.split("-").map(Number); return mo === 1 ? `${y - 1}-12` : `${y}-${String(mo - 1).padStart(2, "0")}`; };
      const pm = prevM(A.monthOf(today)), ppm = prevM(pm);
      const revOf = (m) => A.sum(A.STREAMS, ([acct]) => (M.revByStream[acct] && M.revByStream[acct][m]) || 0);
      const billedOf = (m) => A.sum(M.T.invoices.filter((i) => (i.invoice_date || "").slice(0, 7) === m), (i) => A.cents(i.amount));
      const monthCmp = (now, then, hasThen) => (M.revMonths.includes(ppm) || billedOf(ppm) ? (now === then ? { text: `No change vs ${A.monthName(ppm)}`, bad: false } : { text: `${now > then ? "▲" : "▼"} ${C.short(Math.abs(now - then))} vs ${A.monthName(ppm)}`, bad: false }) : { text: "No earlier month to compare", bad: false });
      const closedMonths = M.revMonths.filter((m) => m <= pm).slice(-6);
      const revSer = closedMonths.map((m) => ({ d: A.monthEnd(m), v: revOf(m) }));
      const billSer = closedMonths.map((m) => ({ d: A.monthEnd(m), v: billedOf(m) }));
      const U = A.usage(M), cards = (list, cls, sec) => list.map((x) => `<div class="${cls}">${sec ? x.replace('class="kpi', 'class="kpi kpi--secondary') : x}</div>`).join("");
      const useSer = U.months.slice(-6).map((m) => ({ d: A.monthEnd(m), v: U.all(m) }));
      const useCmp = U.prev ? { text: `${U.revenue >= U.all(U.prev) ? "▲" : "▼"} ${C.short(Math.abs(U.revenue - U.all(U.prev)))} vs ${A.monthName(U.prev)}`, bad: false } : { text: "No earlier month to compare", bad: false };
      // four numbers up front: what was earned, how much of it was usage, what is owed, how fast it is collected
      const bans = cards([
        C.ban({ label: `Revenue in ${A.monthName(pm)}`, value: money0(revOf(pm)), href: "#/revenue", cmp: monthCmp(revOf(pm), revOf(ppm), true), spark: revSer.length > 1 ? C.spark(revSer, { name: "Revenue by month", fmt: A.money, short: C.short }) : "" }),
        C.ban({ label: U.last ? `Usage revenue in ${A.monthName(U.last)}` : "Usage revenue", value: money0(U.revenue), href: "#/analytics/usage", cmp: useCmp, spark: useSer.length > 1 ? C.spark(useSer, { name: "Usage revenue by month", fmt: A.money, short: C.short }) : "" }),
        C.ban({ label: "Open AR", value: money0(M.openAR), href: "#/invoices", cmp: cmpMoney("openAR", "up"), spark: C.spark(ser("openAR"), { name: "Open AR", fmt: A.money, short: C.short, bad: false }) }),
        C.ban({ label: "DSO (days)", value: dsoNow == null ? "n/a" : dsoNow.toFixed(1), href: "#/analytics", cmp: dsoCmp, spark: dsoSer.length ? C.spark(dsoSer, { name: "DSO in days", fmt: (v) => v.toFixed(1), short: (v) => v.toFixed(1) }) : "" }),
      ], "col-3");
      const small = cards([
        C.ban({ label: `Billed in ${A.monthName(pm)}`, value: money0(billedOf(pm)), href: "#/invoices", cmp: monthCmp(billedOf(pm), billedOf(ppm), true), spark: billSer.length > 1 ? C.spark(billSer, { name: "Billed by month", fmt: A.money, short: C.short }) : "" }),
        C.ban({ label: "Deferred revenue", value: money0(M.deferred), href: "#/revenue", cmp: cmpMoney("deferred", null), spark: C.spark(ser("deferred"), { name: "Deferred revenue", fmt: A.money, short: C.short }) }),
        C.ban({ label: "Unapplied cash", value: money0(M.unapplied), href: "#/cash", cmp: cmpMoney("unapplied", "up"), spark: C.spark(ser("unapplied"), { name: "Unapplied cash", fmt: A.money, short: C.short, bad: M.unapplied > 0 }) }),
        C.ban({ label: "Revenue quarter to date", value: money0(M.revQtd), href: "#/revenue", cmp: { text: "From the journal" } }),
      ], "col-3", true);

      const total = A.sum(Object.values(M.bucketTotals), (x) => x);
      const over30 = M.bucketTotals["31-60"] + M.bucketTotals["61-90"] + M.bucketTotals["90+"];
      const curPct = total ? Math.round((M.bucketTotals.Current / total) * 100) : 100;
      const title = total === 0 ? "Nothing is open" : over30 === 0 ? "No invoice is more than 30 days past due" : `${A.money0(over30)} (${Math.round((over30 / total) * 100)}%) of open AR is more than 30 days past due`;
      const tg = (LL.company.console && LL.company.console.targets) || { dso_days: 45, current_pct: 85, ai_auto_rate_pct: 70 };
      const aiTotal = M.ai.length, aiAuto = M.ai.filter((r) => r.gate_decision === "auto").length;
      const aiRate = aiTotal ? Math.round((aiAuto / aiTotal) * 100) : null;
      const bullets = [
        dsoNow == null ? "" : C.bullet({ label: "DSO", value: dsoNow, target: tg.dso_days, max: tg.dso_days * 2, fmt: (v) => v.toFixed(1) + " days", goodWhen: "low", bands: [0.5, 0.75, 1] }),
        C.bullet({ label: "Share of AR that is current", value: curPct, target: tg.current_pct, max: 100, fmt: (v) => v + "%", goodWhen: "high", bands: [0.6, 0.85, 1] }),
        aiRate == null ? "" : C.bullet({ label: "AI matches applied without a person", value: aiRate, target: tg.ai_auto_rate_pct, max: 100, fmt: (v) => v + "%", goodWhen: "high", bands: [0.5, 0.7, 1], note: `${aiAuto} of ${aiTotal} suggestions` }),
      ].join("");

      const att = LL.attention(M);
      const attHtml = att.length ? `<ul class="list">${att.map((a) => `<li><a class="list__item" href="${esc(a.href)}"><span class="list__main"><span class="list__title"><span class="dot" aria-hidden="true"></span>${esc(a.title)}</span><span class="list__sub">${esc(a.sub)}</span></span><span class="list__go">${esc(a.go)}</span></a></li>`).join("")}</ul>`
        : LL.ui.empty("Nothing needs attention", "Every payment is applied, nothing is badly past due, and no month is waiting to close.");

      const held = M.summary.controls_total - M.summary.controls_failed;
      const body = todayPlane(M, att) + `
        <section class="grid" aria-label="Key numbers">${bans}</section>
        <div class="grid section">
          <section class="col-7" aria-labelledby="att-h">
            <div class="section__head"><h2 class="section__title" id="att-h">Needs attention</h2><span class="section__note">${att.length} item${att.length === 1 ? "" : "s"} &middot; <a class="an-ctlink" href="#/analytics" data-act="toCycle">Cycle time and throughput &rarr;</a></span></div>
            <div class="surface surface--flush">${attHtml}</div>
          </section>
          <section class="col-5" aria-labelledby="age-h">
            <div class="surface">
              <h2 class="chart-title" id="age-h">${esc(title)}</h2>
              <p class="chart-sub">Open AR by days past due, ${A.money(total)} in total. Click a bar to see the invoices.</p>
              ${C.agingBars(M)}
            </div>
          </section>
        </div>
        <details class="an-detail"><summary>More numbers and targets</summary>
          <div class="grid">${small}</div>
          <div class="surface section">${bullets}</div>
        </details>`;
      return {
        title: "Overview", work: false,
        sub: `<a href="#/controls">${held} of ${M.summary.controls_total} controls ${held === M.summary.controls_total ? "held" : "held, " + M.summary.controls_failed + " failed"}${M.caught.length ? ` &middot; ${M.caught.length} potential defect${M.caught.length === 1 ? "" : "s"} caught` : ""}</a>. Every number comes from the engine.`,
        body,
      };
    },
  };
})();
