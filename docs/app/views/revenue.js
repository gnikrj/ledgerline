// Revenue and Close.
(function () {
  "use strict";
  const LL = window.LL, A = LL.A, esc = LL.esc, U = LL.ui, C = LL.charts;

  function pivot(M, tableKey, title, note) {
    const rows = M.T[tableKey];
    const periods = [...new Set(rows.map((r) => r.period))], items = [];
    rows.forEach((r) => { if (!items.includes(r.line_item)) items.push(r.line_item); });
    const get = (p, i) => { const r = rows.find((x) => x.period === p && x.line_item === i); return r ? r.amount : null; };
    const bold = (i) => /balance|difference/.test(i);
    const head = `<tr><th scope="col">${esc(title)} ($)</th>${periods.map((p) => `<th scope="col" class="num">${esc(p.replace(/^to /, "To "))}</th>`).join("")}</tr>`;
    const body = items.map((i) => `<tr${bold(i) ? ' class="is-total"' : ""}><td>${esc(i)}</td>${periods.map((p) => { const v = get(p, i); return `<td class="num">${v == null ? "" : A.moneyS(v).slice(1)}</td>`; }).join("")}</tr>`).join("");
    return `<div class="section"><div class="section__head"><h3 class="section__title">${esc(title)}</h3><span class="section__note">${esc(note)}</span></div><div class="surface surface--flush"><div class="table-wrap"><table class="table"><thead>${head}</thead><tbody>${body}</tbody></table></div></div></div>`;
  }


  // ---- period comparison (current vs prior month, quarter, year to date) ----
  const PERIODS = [["cm", "This month"], ["pm", "Last month"], ["cq", "This quarter"], ["pq", "Last quarter"], ["ytd", "Year to date"]];
  LL.revPeriod = LL.revPeriod || "pm";
  LL.act = LL.act || {};
  LL.act.revPeriod = (el) => { LL.revPeriod = el.dataset.v; LL.render(); };

  const addMonths = (m, n) => { let x = m; for (let i = 0; i < Math.abs(n); i++) x = n > 0 ? A.nextMonth(x) : prevMonth(x); return x; };
  const prevMonth = (m) => { const [y, mo] = m.split("-").map(Number); return mo === 1 ? `${y - 1}-12` : `${y}-${String(mo - 1).padStart(2, "0")}`; };
  const qStartMonth = (m) => A.quarterStart(m + "-01").slice(0, 7);
  const qName = (m) => `Q${Math.floor((Number(m.slice(5, 7)) - 1) / 3) + 1} ${m.slice(0, 4)}`;
  const span = (a, b) => { const out = []; for (let m = a; m <= b; m = A.nextMonth(m)) out.push(m); return out; };

  function periodRange(key, today) {
    const cur = A.monthOf(today), lastM = prevMonth(cur), q = qStartMonth(cur), pq = addMonths(q, -3);
    switch (key) {
      case "cm": return { label: `${A.monthLabel(cur)} to date`, months: [cur], prior: { label: A.monthLabel(lastM), months: [lastM] }, open: true };
      case "pm": return { label: A.monthLabel(lastM), months: [lastM], prior: { label: A.monthLabel(prevMonth(lastM)), months: [prevMonth(lastM)] } };
      case "cq": return { label: `${qName(q)} to date`, months: span(q, cur), prior: { label: qName(pq), months: span(pq, addMonths(pq, 2)) }, open: true };
      case "pq": return { label: qName(pq), months: span(pq, addMonths(pq, 2)), prior: { label: qName(addMonths(pq, -3)), months: span(addMonths(pq, -3), addMonths(pq, -1)) } };
      default: { const y0 = cur.slice(0, 4) + "-01", py = String(Number(cur.slice(0, 4)) - 1);
        return { label: `${cur.slice(0, 4)} to date`, months: span(y0, cur), prior: { label: `${py}, same months`, months: span(py + y0.slice(4), py + cur.slice(4)) }, open: true }; }
    }
  }

  function periodSection(M) {
    const key = LL.revPeriod, P = periodRange(key, M.today || LL.state.today);
    const has = (months) => months.some((m) => M.revMonths.includes(m));
    const amt = (acct, months) => A.sum(months, (m) => (M.revByStream[acct] && M.revByStream[acct][m]) || 0);
    const priorKnown = has(P.prior.months);
    const rows = A.STREAMS.map(([acct, label]) => ({ label, cur: amt(acct, P.months), prior: amt(acct, P.prior.months) }));
    const tot = { label: "Total", cur: A.sum(rows, (r) => r.cur), prior: A.sum(rows, (r) => r.prior) };
    const max = Math.max(1, ...rows.map((r) => Math.max(r.cur, priorKnown ? r.prior : 0)));
    const chg = (r) => { if (!priorKnown) return ["", ""]; const d = r.cur - r.prior; return [(d < 0 ? "-" : d > 0 ? "+" : "") + A.money0(Math.abs(d)).replace("-", ""), r.prior ? `${d >= 0 ? "+" : "-"}${Math.abs(Math.round((d / r.prior) * 100))}%` : (r.cur ? "new" : "")]; };
    const bar = (v, cls) => `<span class="rev-bar${cls ? " " + cls : ""}" style="width:${Math.round((v / max) * 100)}%"></span>`;
    let title;
    const d = tot.cur - tot.prior;
    if (P.open && tot.cur === 0) title = `${P.label}: nothing recognized yet. Ratable revenue posts when the month closes`;
    else if (!priorKnown) title = `${P.label} revenue is ${A.money0(tot.cur)}. There's no earlier period to compare`;
    else title = `${P.label} revenue was ${A.money0(tot.cur)}, ${d === 0 ? "level with" : `${A.money0(Math.abs(d))} ${d > 0 ? "more" : "less"} than`} ${P.prior.label}`;
    const chips = `<div class="btn-row" role="group" aria-label="Revenue period">${PERIODS.map(([v, l]) => `<button type="button" class="chip" data-act="revPeriod" data-v="${v}" aria-pressed="${v === key}">${l}</button>`).join("")}</div>`;
    const tr = (r, total) => { const [c1, c2] = chg(r); return `<tr${total ? ' class="is-total"' : ""}><td>${esc(r.label)}</td>
      <td class="num">${A.money0(r.cur).slice(1)}</td><td class="rev-cell">${total ? "" : bar(r.cur) + (priorKnown ? bar(r.prior, "rev-bar--prior") : "")}</td>
      <td class="num">${priorKnown ? A.money0(r.prior).slice(1) : "—"}</td><td class="num">${c1}</td><td class="num">${c2}</td></tr>`; };
    return `<section class="section"><div class="surface">
      <div class="section__head"><h2 class="chart-title">${esc(title)}</h2></div>
      ${chips}
      <p class="chart-sub" style="margin-top:var(--space-3)">${esc(P.label)} compared with ${esc(P.prior.label)}, by stream, from the journal. Dark bar: this period. Light bar: the period before.${P.open ? " This period is still open, so ratable revenue for the current month is not in yet." : ""}</p>
      <div class="table-wrap"><table class="table"><thead><tr><th scope="col">Stream</th><th scope="col" class="num">${esc(P.label)} ($)</th><th scope="col"><span class="sr-only">Comparison bars</span></th><th scope="col" class="num">${esc(P.prior.label)} ($)</th><th scope="col" class="num">Change ($)</th><th scope="col" class="num">Change (%)</th></tr></thead>
      <tbody>${rows.map((r) => tr(r)).join("")}${tr(tot, true)}</tbody></table></div>
    </div></section>`;
  }

  LL.views.revenue = {
    page(M) {
      const closed = M.months.filter((m) => m.status === "closed").map((m) => m.month);
      const tot = (m) => A.sum(A.STREAMS, ([a]) => (M.revByStream[a] && M.revByStream[a][m]) || 0);
      let title = "No revenue has been recognized yet";
      if (closed.length >= 2) {
        const a = closed[closed.length - 1], b = closed[closed.length - 2], d = tot(a) - tot(b);
        title = `${A.monthName(a)} revenue was ${A.money0(tot(a))}, ${d === 0 ? "the same as" : (d > 0 ? A.money0(d) + " more than" : A.money0(-d) + " less than")} ${A.monthName(b)}`;
      } else if (closed.length === 1) title = `${A.monthName(closed[0])} revenue was ${A.money0(tot(closed[0]))}`;
      const body = `
        ${periodSection(M)}
        <section class="section"><div class="surface">
          <h2 class="chart-title">${esc(title)}</h2>
          <p class="chart-sub">Revenue by stream and month, from the journal. Same scale in every chart. Dashed bars are months that are still open: ratable revenue posts when a month closes.</p>
          ${C.smallMultiples(M)}</div></section>
        <section class="section"><div class="notice">Billing is not revenue. Under ASC 606 you recognize revenue as you satisfy each obligation, so an annual invoice sits in deferred revenue and is released day by day, while usage becomes revenue when it is used even if it is billed later.</div></section>
        ${pivot(M, "rollforward_deferred_revenue", "Deferred revenue roll-forward", "Beginning, plus billed, minus recognized, equals ending, and ties to the ledger")}
        ${pivot(M, "rollforward_unbilled", "Unbilled (contract asset) roll-forward", "Usage earned but not yet invoiced")}
        <section class="section"><div class="section__head"><h2 class="section__title">Revenue obligations</h2><span class="section__note">Price allocated to each promise, and how much is recognized</span></div><div class="surface surface--flush">${U.table([
          { label: "Contract", html: (o) => U.link("#/contracts/" + o.contract, o.contract) }, { label: "Line", html: (o) => esc(o.line) }, { label: "Kind", html: (o) => esc(o.kind.replace(/_/g, " ")) },
          { label: "Starts", cls: "nowrap", html: (o) => A.longDate(o.start) }, { label: "Ends", cls: "nowrap", html: (o) => A.longDate(o.end) },
          { label: "Allocated ($)", num: true, html: (o) => A.moneyS(o.allocated_price).slice(1) }, { label: "Recognized ($)", num: true, html: (o) => A.moneyS(o.recognized).slice(1) }, { label: "Remaining ($)", num: true, html: (o) => A.moneyS(o.remaining).slice(1) },
        ], M.T.obligations)}</div></section>`;
      return { title: "Revenue", work: false, sub: "What has been earned, by stream, and what is still waiting to be earned.", body };
    },
  };

  // ---- close ----
  LL.views.close = {
    page(M) {
      const next = M.nextToClose;
      const ties = M.tbTies;
      const body = `
        <section class="section"><div class="surface surface--flush">${U.table([
          { label: "Month", html: (m) => `<b>${esc(A.monthLabel(m.month))}</b>` }, { label: "Ends", cls: "nowrap", html: (m) => A.longDate(m.end) },
          { label: "Status", html: (m) => (m.status === "closed" ? U.badge("Closed", "good") : m.status === "ready" ? U.badge(m.pastEnd ? "Ready to close, overdue" : "Ready to close", "attention") : U.badge("Open, " + A.dayDiff(M.today, m.end) + " days to go")) },
          { label: "", cls: "table__actions", html: (m) => m.status === "closed" ? "" : (next && next.month === m.month ? `<button class="btn btn--primary btn--small" type="button" data-act="closeMonth" data-m="${m.month}" ${m.status === "ready" ? "" : "disabled"}>Close ${esc(A.monthName(m.month))}</button>` : `<span class="muted">Close ${esc(A.monthName(next.month))} first</span>`) },
        ], M.months)}</div>
        ${next && next.status !== "ready" ? `<p class="section__note" style="margin-top:var(--space-3)">${esc(A.monthName(next.month))} can be closed on ${A.longDate(next.end)} or later. Use +1 week or Go to month end above.</p>` : ""}</section>
        <section class="section"><div class="section__head"><h2 class="section__title">Trial balance as of ${A.longDate(M.today)}</h2><span>${ties ? U.badge("Debits equal credits: ties", "good") : U.badge("Does NOT tie", "bad")}</span></div>
        <div class="surface surface--flush">${U.table([
          { label: "Account", html: (r) => esc(r.account) }, { label: "Debit ($)", num: true, html: (r) => (r.debit ? A.moneyS(r.debit).slice(1) : "") }, { label: "Credit ($)", num: true, html: (r) => (r.credit ? A.moneyS(r.credit).slice(1) : "") },
        ].map((c) => c), M.tbRows.concat(M.tbTotal ? [{ account: "Total", debit: M.tbTotal.debit, credit: M.tbTotal.credit }] : []), { rowClass: (r) => (r.account === "Total" ? "is-total" : "") })}</div></section>`;
      return { title: "Close", work: false, sub: "Closing a month bills usage in arrears, recognizes the month's revenue, and runs every control.", body };
    },
  };
  LL.act.closeMonth = function (el) {
    const m = el.dataset.m, M0 = LL.M;
    LL.commit({ events: [{ ev: A.ev.close(M0.today, { period: m }) }], msg: (b, a) => A.closeSummary(b, a, m).text });
  };
})();
