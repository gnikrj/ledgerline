// Analytics: where cash time goes. A story screen on top, dense tables below.
// No accounting here: every figure is a sum, ratio or filter over the engine's own tables
// (clocks, flow, invoices, payments, aging, ai_log), replayed at past dates for the trend charts.
(function () {
  "use strict";
  // Axis labels: always the first and last point; others only when there is room (Tufte range-frame spirit).
  const thinTicks = (pts, gap = 0.22) => { if (pts.length <= 2) return pts; const last = pts[pts.length - 1], out = [pts[0]]; for (const p of pts.slice(1, -1)) if (p.x - out[out.length - 1].x >= gap && last.x - p.x >= gap) out.push(p); out.push(last); return out; };
  const LL = window.LL, A = LL.A, esc = LL.esc, C = LL.charts;

  // ---- period control (trend charts only) ----------------------------------------------------------
  const PERIODS = [["3m", "Last 3 months"], ["6m", "Last 6 months"], ["ytd", "Year to date"]];
  LL.anPeriod = LL.anPeriod || "3m";
  LL.act.anPeriod = (el) => { LL.anPeriod = el.dataset.v; LL.render(); };
  const periodStart = (key, today) => (key === "ytd" ? today.slice(0, 4) + "-01-01" : A.shiftDate(today, key === "6m" ? -6 : -3));
  const chips = () => `<div class="btn-row" role="group" aria-label="Trend period">${PERIODS.map(([v, l]) => `<button type="button" class="chip" data-act="anPeriod" data-v="${v}" aria-pressed="${v === LL.anPeriod}">${l}</button>`).join("")}</div>`;

  // ---- replay the engine at past dates (cached by date and the user's events up to then) ---------------
  const cache = new Map();
  const userKey = (d) => JSON.stringify(LL.state.user.filter((u) => u.ev.date <= d).map((u) => u.ev));
  const isStage = (name, key) => name.startsWith(key);
  const mean = (xs) => (xs.length ? xs.reduce((a, b) => a + b, 0) / xs.length : null);
  const payDays = (m) => m.T.clocks.filter((c) => isStage(c.stage, "days to pay") && c.days !== "open").map((c) => Number(c.days));

  function pointAt(d) {
    const k = d + "|" + userKey(d);
    if (cache.has(k)) return cache.get(k);
    let v = null;
    try {
      const sc = A.buildScenario(LL.company, LL.state.user, d);
      const out = LL.run(sc, d);
      if (out.ok) {
        const m = A.model(out, sc, d);
        const from = A.addDays(d, -90);
        const bill90 = A.sum(m.T.invoices.filter((i) => i.invoice_date > from && i.invoice_date <= d), (i) => A.cents(i.amount));
        const cur = m.bucketTotals.Current;
        v = {
          d, ar: m.openAR, cur, bill90, dso: m.dso, bpdso: bill90 ? Math.round((cur * 90 / bill90) * 10) / 10 : null,
          buckets: m.bucketTotals, over30: m.bucketTotals["31-60"] + m.bucketTotals["61-90"] + m.bucketTotals["90+"],
          avgPay: mean(payDays(m)), inv: m.T.invoices.map((i) => [i.invoice_date, A.cents(i.amount)]),
        };
      }
    } catch (e) { v = null; }
    cache.set(k, v);
    return v;
  }
  // CEI = (begin AR + sales - end AR) / (begin AR + sales - end current AR), as a percent.
  function withCei(p, prior) {
    if (!p) return null;
    let cei = null;
    if (prior) {
      const sales = A.sum(p.inv.filter((i) => i[0] > prior.d && i[0] <= p.d), (i) => i[1]);
      const den = prior.ar + sales - p.cur;
      if (den > 0) cei = Math.round(((prior.ar + sales - p.ar) / den) * 1000) / 10;
    }
    return Object.assign({}, p, { cei });
  }
  // month-end points (plus today), with the month-end before the first as the opening balance
  function monthlyPoints(today) {
    const first = LL.company.events.map((e) => e.date).sort()[0];
    const ends = [];
    for (let m = A.monthOf(first); A.monthEnd(m) < today; m = A.nextMonth(m)) ends.push(A.monthEnd(m));
    const dates = [A.addDays(A.monthOf(first) + "-01", -1)].concat(ends, [today]);
    const raw = dates.map(pointAt);
    // CEI only for completed months: a partial month would read as near zero
    return dates.map((d, i) => { if (i === 0) return null; const p = withCei(raw[i], raw[i - 1]); if (p && d === today && d !== A.monthEnd(A.monthOf(d))) p.cei = null; return p; }).filter(Boolean);
  }
  // weekly points (Sundays) plus today, from the window start, not before the first events settle
  function weeklyPoints(today, start) {
    const first = LL.company.events.map((e) => e.date).sort()[0];
    const lo = start > A.addDays(first, 20) ? start : A.addDays(first, 20);
    const out = [];
    for (let d = lo; d < today; d = A.addDays(d, 1)) if (new Date(d + "T00:00:00Z").getUTCDay() === 0) out.push(d);
    out.push(today);
    return out.map(pointAt).filter(Boolean);
  }

  // ---- small helpers -----------------------------------------------------------------------------------
  const plural = (n, w, ws) => `${n} ${n === 1 ? w : ws || w + "s"}`;
  const d1 = (x) => x.toFixed(1);
  const dayLabel = (d) => A.longDate(d).replace(/, \d+$/, "");
  const stageName = (s) => s.split(" (")[0].replace(/^./, (c) => c.toUpperCase());
  const stageSub = (s) => (s.includes("(") ? s.slice(s.indexOf("(") + 1, -1) : "");

  // ---- line panel: svg for the line, HTML for dots and labels (so text never scales) ------------------------
  // lines: [{pts:[{x,y}], cls, label, dotCls}] x in [0,1], y in data units; lo/hi shared by the lines of one panel
  function linePanel(name, from, lines, fmtEnd, ref) {
    const ys = lines.flatMap((l) => l.pts.map((p) => p.y)); if (ref) ys.push(ref.y);
    let lo = Math.min(...ys), hi = Math.max(...ys);
    if (hi === lo) { hi += 1; lo -= 1; }
    const pad = (hi - lo) * 0.15; lo -= pad; hi += pad;
    const H = 72; // matches --chart-panel-h
    const Y = (v) => (1 - (v - lo) / (hi - lo)) * 100;
    const X = (x) => x * 100;
    const svg = lines.map((l) => `<polyline class="an-ln__line ${l.cls}" points="${l.pts.map((p) => `${X(p.x).toFixed(2)},${Y(p.y).toFixed(2)}`).join(" ")}"/>`).join("");
    // end labels, nudged apart if they would touch
    const ends = lines.map((l) => ({ l, top: Y(l.pts[l.pts.length - 1].y), x: X(l.pts[l.pts.length - 1].x), y: l.pts[l.pts.length - 1].y }));
    const minGap = (14 / H) * 100;
    const sorted = ends.slice().sort((a, b) => a.top - b.top);
    for (let i = 1; i < sorted.length; i++) if (sorted[i].top - sorted[i - 1].top < minGap) sorted[i].top = sorted[i - 1].top + minGap;
    const html = ends.map((e) => `<span class="an-ln__dot ${e.l.dotCls || ""}" style="left:${e.x.toFixed(2)}%;top:${Y(e.y).toFixed(2)}%"></span><span class="an-ln__label ${e.l.labelCls || ""}" style="top:${e.top.toFixed(2)}%">${esc(e.l.label)} <b>${esc(fmtEnd(e.y))}</b></span>`).join("");
    const refHtml = ref ? `<span class="an-ln__ref" style="top:${Y(ref.y).toFixed(2)}%"></span><span class="an-ln__reflabel" style="top:${Y(ref.y).toFixed(2)}%">${esc(ref.label)}</span>` : "";
    return `<div class="an-panel"><div class="an-panel__name">${esc(name)}<span class="an-panel__from">${esc(from)}</span></div>
      <div class="an-ln">${refHtml}<svg viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true" focusable="false">${svg}</svg>${html}</div></div>`;
  }
  function xAxis(pts, lab) {
    return `<div class="an-panel an-panel--axis"><div class="an-panel__name"></div><div class="an-ln an-ln--axis" aria-hidden="true">${thinTicks(pts).map((p) => `<span class="an-ln__tick" style="left:${(p.x * 100).toFixed(2)}%">${esc(lab ? lab(p) : dayLabel(p.d))}</span>`).join("")}</div></div>`;
  }
  function chartHead(title, sub, extra) {
    return `<div class="section__head"><h2 class="chart-title">${esc(title)}</h2>${extra || ""}</div><p class="chart-sub">${sub}</p>`;
  }

  // ---- 1. cash cycle waterfall ---------------------------------------------------------------------------------
  function cycle(M) {
    const T = M.T, today = M.today;
    const paid = T.clocks.filter((c) => isStage(c.stage, "days to pay") && c.days !== "open" && M.invById[c.item]);
    const openPay = T.clocks.filter((c) => isStage(c.stage, "days to pay") && c.days === "open");
    const rows = paid.map((c) => {
      const inv = M.invById[c.item], days = Number(c.days), terms = A.dayDiff(inv.invoice_date, inv.due_date);
      return { inV: Math.min(days, terms), late: Math.max(0, days - terms), days };
    });
    const bill = mean(T.clocks.filter((c) => isStage(c.stage, "billing lag") && c.days !== "open").map((c) => Number(c.days)));
    const apply = mean(T.clocks.filter((c) => isStage(c.stage, "days to apply") && c.days !== "open").map((c) => Number(c.days)));
    if (!rows.length) return { html: `<section class="section"><div class="surface"><h2 class="chart-title">No invoice has been paid yet</h2><p class="chart-sub">The cash cycle appears once the first payment lands.</p></div></section>`, n: 0 };
    const stages = [
      { key: "bill", label: "Billing lag", sub: "trigger to invoice", v: bill || 0 },
      { key: "terms", label: "Invoice to due date", sub: "time customers are allowed", v: mean(rows.map((r) => r.inV)) },
      { key: "late", label: "Due date to paid", sub: "time past the due date", v: mean(rows.map((r) => r.late)) },
      { key: "apply", label: "Paid to applied", sub: "cash received to applied", v: apply || 0 },
    ];
    const total = A.sum(stages, (s) => s.v);
    const big = stages.slice().sort((a, b) => b.v - a.v)[0];
    const late = stages[2].v, terms = stages[1].v;
    let title;
    if (big.key === "late") title = `Customers paying after the due date adds ${d1(late)} days, the biggest stage of a ${d1(total)}-day cash cycle`;
    else if (big.key === "terms") title = late > 0.05 ? `Payment terms take ${d1(terms)} of ${d1(total)} days, and customers paying after the due date add ${d1(late)} more` : `Payment terms take ${d1(terms)} of ${d1(total)} days, and customers pay on time on average`;
    else title = `${big.label} is the biggest stage at ${d1(big.v)} of ${d1(total)} days`;
    let cum = 0;
    const max = Math.max(total, 1);
    const wf = stages.map((s) => {
      const left = (cum / max) * 100; cum += s.v;
      return `<div class="an-wf__row${s.key === "late" ? " is-key" : ""}"><span class="an-wf__label">${esc(s.label)}<small>${esc(s.sub)}</small></span>
        <span class="an-wf__track"><span class="an-wf__bar${s.key === "late" && s.v > 0.05 ? " is-attention" : ""}" style="left:${left.toFixed(2)}%;width:${((s.v / max) * 100).toFixed(2)}%"></span></span>
        <span class="an-wf__val">${d1(s.v)} days</span></div>`;
    }).join("") + `<div class="an-wf__row an-wf__row--total"><span class="an-wf__label">Billing to applied cash<small>average per paid invoice</small></span><span class="an-wf__track"><span class="an-wf__bar" style="left:0;width:100%"></span></span><span class="an-wf__val">${d1(total)} days</span></div>`;
    const text = `Average days per stage: ${stages.map((s) => `${s.label} ${d1(s.v)}`).join(", ")}. Total ${d1(total)} days.`;
    const oldest = openPay.length ? Math.max(...openPay.map((c) => A.dayDiff(c.start, today))) : 0;
    const note = openPay.length ? `${plural(openPay.length, "invoice is", "invoices are")} still unpaid, the oldest for ${plural(oldest, "day")}. Their wait is not in these averages.` : "Every invoice issued has been paid.";
    const html = `<section class="section"><div class="surface">${chartHead(title, `Average days in each stage across ${plural(rows.length, "paid invoice")}. Each bar starts where the one above it ends.`)}
      <div class="an-wf" role="img" aria-label="${esc(text)}">${wf}</div>
      <p class="an-note"><span class="dot" aria-hidden="true"></span>${esc(note)}</p></div></section>`;
    return { html, n: rows.length, total, late, terms, avgPay: mean(rows.map((r) => r.days)) };
  }

  // ---- 2. DSO vs best possible DSO and CEI ---------------------------------------------------------------
  function trends(M, monthly) {
    const start = periodStart(LL.anPeriod, M.today);
    let pts = monthly.filter((p) => p.d >= start);
    if (pts.length < 2) pts = monthly.slice(-2);
    const havePts = pts.filter((p) => p.dso != null && p.bpdso != null);
    if (havePts.length < 1) return { html: "", targets: "" };
    const t0 = Date.parse(pts[0].d + "T00:00:00Z"), t1 = Date.parse(pts[pts.length - 1].d + "T00:00:00Z");
    const xOf = (p) => (t1 === t0 ? 1 : (Date.parse(p.d + "T00:00:00Z") - t0) / (t1 - t0));
    const px = pts.map((p) => ({ x: xOf(p), d: p.d }));
    const last = pts[pts.length - 1], firstP = pts[0];
    const gap = last.dso != null && last.bpdso != null ? last.dso - last.bpdso : null;
    const title = gap == null ? "DSO is not available yet" : gap > 0.05 ? `DSO is ${d1(last.dso)} days. With nothing past due it would be ${d1(last.bpdso)}, so past-due invoices cost ${d1(gap)} days` : `DSO is ${d1(last.dso)} days, the best it can be: nothing is past due`;
    const mk = (key) => pts.filter((p) => p[key] != null).map((p) => ({ x: xOf(p), y: p[key] }));
    const fromTxt = (key, fmt) => { const p = pts.find((q) => q[key] != null); return p ? `from ${fmt(p[key])} on ${dayLabel(p.d)}` : ""; };
    const panels = [];
    if (mk("dso").length) panels.push(linePanel("DSO and best possible DSO (days)", fromTxt("dso", d1), [
      { pts: mk("dso"), cls: "an-ln__line--data", dotCls: "", label: "DSO" },
      { pts: mk("bpdso"), cls: "an-ln__line--ctx", dotCls: "is-ctx", label: "Best possible", labelCls: "is-ctx" },
    ], d1));
    if (mk("cei").length) panels.push(linePanel("Collection effectiveness index (%)", fromTxt("cei", (v) => v.toFixed(0) + "%"), [{ pts: mk("cei"), cls: "an-ln__line--data", label: "CEI" }], (v) => v.toFixed(0) + "%"));
    const lastCei = pts.slice().reverse().find((p) => p.cei != null), cl = lastCei ? lastCei.cei : null;
    const text = `Trend from ${A.longDate(firstP.d)} to ${A.longDate(last.d)}. DSO ${firstP.dso == null ? "n/a" : d1(firstP.dso)} to ${last.dso == null ? "n/a" : d1(last.dso)} days. Best possible DSO ${firstP.bpdso == null ? "n/a" : d1(firstP.bpdso)} to ${last.bpdso == null ? "n/a" : d1(last.bpdso)} days.${cl != null ? ` Collection effectiveness ${cl.toFixed(0)} percent for the month ending ${A.longDate(lastCei.d)}.` : ""}`;
    const tg = (LL.company.console && LL.company.console.targets) || {};
    const ceiTarget = tg.cei_pct || 80;
    const bullets = [
      last.dso == null ? "" : C.bullet({ label: "DSO", value: last.dso, target: tg.dso_days || 45, max: (tg.dso_days || 45) * 2, fmt: (v) => d1(v) + " days", goodWhen: "low", bands: [0.5, 0.75, 1] }),
      cl == null ? "" : C.bullet({ label: "Collection effectiveness", value: cl, target: ceiTarget, max: 100, fmt: (v) => v.toFixed(0) + "%", goodWhen: "high", bands: [0.6, 0.8, 1], note: lastCei ? "month ended " + dayLabel(lastCei.d) : "" }),
    ].join("");
    const html = `<section class="section"><div class="surface">${chartHead(title, "Month-ends and today, same dates on every panel. Dark line: DSO. Gray line: DSO if every open invoice were current.")}
      <div class="an-panels" role="img" aria-label="${esc(text)}">${panels.join("")}${xAxis(px)}</div></div></section>`;
    const targets = `<section class="section"><div class="surface"><h2 class="chart-title">Against targets</h2><p class="chart-sub">Illustrative targets, not engine output.</p>${bullets}
      <p class="an-foot">Best possible DSO = current AR / credit sales x days. CEI = (begin AR + sales - end AR) / (begin AR + sales - end current AR). Credit sales are invoices dated in the 90 days to each date, with days = 90, the same window as DSO. CEI is shown for completed months only. Month-end replays of the engine.</p></div></section>`;
    return { html, targets };
  }

  // ---- 4. payment behavior by customer (dot plot) --------------------------------------------------------------------
  function behavior(M) {
    const byC = {};
    for (const c of M.T.clocks) {
      if (!isStage(c.stage, "days to pay") || c.days === "open") continue;
      const inv = M.invById[c.item]; if (!inv) continue;
      (byC[inv.customer] = byC[inv.customer] || []).push({ days: Number(c.days), terms: A.dayDiff(inv.invoice_date, inv.due_date) });
    }
    const rows = Object.entries(byC).map(([id, xs]) => {
      const cu = M.custById[id], m = /net\s*(\d+)/i.exec((cu && cu.terms) || "");
      return { id, name: M.custName(id), avg: mean(xs.map((x) => x.days)), n: xs.length, terms: m ? Number(m[1]) : Math.round(mean(xs.map((x) => x.terms))) };
    }).sort((a, b) => b.avg - a.avg - 0 || a.name.localeCompare(b.name));
    if (!rows.length) return `<section class="section"><div class="surface"><h2 class="chart-title">No customer has paid yet</h2></div></section>`;
    const unpaid = M.customers.filter((c) => !byC[c.id]);
    const late = rows.filter((r) => r.avg > r.terms);
    const axisMax = Math.max(10, Math.ceil(Math.max(...rows.map((r) => Math.max(r.avg, r.terms))) / 10) * 10);
    const same = rows.every((r) => r.terms === rows[0].terms);
    const pos = (v) => ((v / axisMax) * 100).toFixed(2);
    const title = late.length ? `${late.length} of ${plural(rows.length, "customer")} pay later than terms on average, ${rows[0].name} slowest at ${d1(rows[0].avg)} days` : `All ${plural(rows.length, "customer")} pay within terms on average`;
    const body = rows.map((r) => {
      const isLate = r.avg > r.terms;
      const lab = `${r.name}: ${d1(r.avg)} days to pay on average across ${plural(r.n, "invoice")}, terms ${r.terms} days${isLate ? `, ${d1(r.avg - r.terms)} days late` : ""}. Open customer.`;
      return `<a class="an-dots__row" href="#/customers/${esc(r.id)}" aria-label="${esc(lab)}"><span class="an-dots__name">${esc(r.name)}</span>
        <span class="an-dots__track"><span class="an-dots__tick" style="left:${pos(r.terms)}%"></span><span class="an-dots__dot${isLate ? " is-attention" : ""}" style="left:${pos(r.avg)}%"></span></span>
        <span class="an-dots__val${isLate ? " is-attention" : ""}">${d1(r.avg)} days</span><span class="an-dots__n">${plural(r.n, "invoice")}</span></a>`;
    }).join("");
    const head = `<div class="an-dots__row an-dots__row--axis" aria-hidden="true"><span></span><span class="an-dots__track an-dots__track--axis"><span class="an-dots__axis" style="left:0">0</span>${same ? `<span class="an-dots__axis is-terms" style="left:${pos(rows[0].terms)}%">terms ${rows[0].terms} days</span>` : ""}<span class="an-dots__axis" style="left:100%">${axisMax}</span></span><span></span><span></span></div>`;
    const text = `Average days to pay by customer, worst first: ${rows.map((r) => `${r.name} ${d1(r.avg)} days against ${r.terms} days of terms`).join("; ")}.`;
    return `<section class="section"><div class="surface">${chartHead(title, `Average days from invoice to first cash, one dot per customer, against the terms line. Worst first. Click a name to open the customer.${unpaid.length ? ` ${plural(unpaid.length, "customer has", "customers have")} not paid an invoice yet and ${unpaid.length === 1 ? "is" : "are"} not shown.` : ""}`)}
      <div class="an-dots" role="group" aria-label="${esc(text)}">${head}${body}</div></div></section>`;
  }

  // ---- 5. cash application ----------------------------------------------------------------------------------------------
  function application(M) {
    const pays = M.payments;
    if (!pays.length) return "";
    const aiApplied = new Set(M.ai.filter((r) => /^auto-applied|^approved by reviewer; applied/.test(r.outcome) && r.gate_decision === "auto").map((r) => r.payment_id));
    const aiApproved = new Set(M.ai.filter((r) => /^approved by reviewer; applied/.test(r.outcome)).map((r) => r.payment_id));
    const matched = new Set(M.scenario.events.filter((e) => e.type === "match" && e.date <= M.today).map((e) => e.payment_id));
    const cat = { rules: { n: 0, c: 0 }, ai: { n: 0, c: 0 }, person: { n: 0, c: 0 }, wait: { n: 0, c: 0 } };
    let cashTotal = 0;
    for (const p of pays) {
      const applied = A.cents(p.applied), un = A.cents(p.unapplied);
      cashTotal += A.cents(p.amount);
      if (applied > 0) { const k = aiApplied.has(p.payment_id) ? "ai" : aiApproved.has(p.payment_id) || matched.has(p.payment_id) ? "person" : "rules"; cat[k].n++; cat[k].c += applied; }
      if (un > 0) { cat.wait.n++; cat.wait.c += un; }
    }
    const pct = (c) => (cashTotal ? Math.round((c / cashTotal) * 100) : 0);
    const items = [["rules", "By rules", "remittance named the invoice"], ["ai", "By AI, no person", "the gate auto-applied it"], ["person", "By a person", "matched by hand or approved an AI match"], ["wait", "Waiting", "unapplied cash"]];
    const maxC = Math.max(1, ...items.map(([k]) => cat[k].c));
    const rowsHtml = items.map(([k, l, s]) => `<div class="hbar hbar--static"><span class="hbar__label an-ap__label">${l}<small>${esc(s)}</small></span>
      <span class="hbar__track"><span class="hbar__fill${k === "wait" && cat[k].c > 0 ? " is-attention" : ""}" style="width:${(cat[k].c / maxC) * 100}%"></span></span><span class="hbar__value">${A.money(cat[k].c)}</span><span class="hbar__pct">${pct(cat[k].c)}%</span></div>`).join("");
    const lead = ["rules", "ai", "person"].sort((a, b) => cat[b].c - cat[a].c)[0];
    const leadLabel = { rules: "rules", ai: "the AI gate", person: "a person" }[lead];
    const title = cat[lead].c > 0 ? `${leadLabel.replace(/^./, (c) => c.toUpperCase())} applied ${pct(cat[lead].c)}% of cash received${cat.wait.c > 0 ? `; ${pct(cat.wait.c)}% (${A.money0(cat.wait.c)}) is still waiting` : ""}` : `${cat.wait.c > 0 ? A.money0(cat.wait.c) + " of cash is waiting to be applied" : "No cash has been applied yet"}`;
    const applyClocks = M.T.clocks.filter((c) => isStage(c.stage, "days to apply"));
    const done = applyClocks.filter((c) => c.days !== "open").map((c) => Number(c.days)), open = applyClocks.filter((c) => c.days === "open");
    const avgApply = mean(done);
    const wait = open.length ? ` ${plural(open.length, "payment is", "payments are")} still waiting, the oldest for ${plural(Math.max(...open.map((c) => A.dayDiff(c.start, M.today))), "day")}.` : "";
    const timeLine = `${avgApply == null ? "No payment has been applied yet." : `Applied in ${d1(avgApply)} days on average, from the day cash arrived (${plural(done.length, "payment")}).`}${wait}`;
    const text = `Cash received ${A.money(cashTotal)}. ${items.map(([k, l]) => `${l} ${A.money(cat[k].c)}, ${pct(cat[k].c)} percent`).join("; ")}. ${timeLine}`;

    // AI gate routes
    const ai = M.ai, auto = ai.filter((r) => r.gate_decision === "auto"), rev = ai.filter((r) => r.gate_decision === "review");
    const reasons = [["confidence", "Confidence below minimum", /confidence/], ["amount", "Amount above limit", /above auto-apply limit/], ["tie", "No exact tie to the invoice", /does not tie|only .* unapplied|not found/], ["payer", "Payer is not the invoice's customer", /belongs to/]];
    const rc = reasons.map(([k, l, re]) => [l, rev.filter((r) => re.test(r.failed_rules)).length]);
    const gateRows = [["Applied by the gate", auto.length, A.sum(auto, (r) => A.cents(r.amount)), false], ["Sent to a person", rev.length, A.sum(rev, (r) => A.cents(r.amount)), false]].map(([l, n, c]) => `<tr><td>${l}</td><td class="num">${n}</td><td class="num">${A.money(c).slice(1)}</td></tr>`).join("")
      + rc.filter((x) => x[1] > 0).map(([l, n]) => `<tr class="an-sub"><td>${esc(l)}</td><td class="num">${n}</td><td class="num"></td></tr>`).join("");
    const tg = (LL.company.console && LL.company.console.targets) || { ai_auto_rate_pct: 70 };
    const aiRate = ai.length ? Math.round((auto.length / ai.length) * 100) : null;
    const gate = ai.length ? `<div class="table-wrap"><table class="table an-gate"><thead><tr><th scope="col">Gate route</th><th scope="col" class="num">Suggestions</th><th scope="col" class="num">Amount ($)</th></tr></thead><tbody>${gateRows}</tbody></table></div>
      <p class="chart-sub" style="margin-top:var(--space-3)">Reasons are counted for every rule a suggestion failed, so one suggestion can appear on more than one line.</p>
      ${C.bullet({ label: "AI matches applied without a person", value: aiRate, target: tg.ai_auto_rate_pct, max: 100, fmt: (v) => v + "%", goodWhen: "high", bands: [0.5, 0.7, 1], note: `${auto.length} of ${ai.length} suggestions` })}` : LL.ui.empty("No AI suggestions yet", "Gate routes appear once the matcher suggests a match.");
    return `<section class="section grid"><div class="col-7"><div class="surface">${chartHead(title, `Cash received, ${A.money(cashTotal)}, by how it was applied. ${esc(timeLine)}`)}
      <div class="hbars" role="img" aria-label="${esc(text)}">${rowsHtml}</div></div></div>
      <div class="col-5"><div class="surface"><h2 class="chart-title">Where the AI gate sends matches</h2><p class="chart-sub">From the AI audit log. The gate applies a match only when confidence, amount, exact tie and payer all pass.</p>${gate}</div></div></section>`;
  }

  // ---- 6. collections: past due by bucket --------------------------------------------------------------------------------
  function collections(M) {
    const start = periodStart(LL.anPeriod, M.today);
    let pts = weeklyPoints(M.today, start);
    if (pts.length < 2) pts = weeklyPoints(M.today, A.addDays(M.today, -60));
    if (pts.length < 1) return "";
    const t0 = Date.parse(pts[0].d + "T00:00:00Z"), t1 = Date.parse(pts[pts.length - 1].d + "T00:00:00Z");
    const xOf = (p) => (t1 === t0 ? 1 : (Date.parse(p.d + "T00:00:00Z") - t0) / (t1 - t0));
    const bks = ["1-30", "31-60", "61-90", "90+"];
    const max = Math.max(1, ...pts.flatMap((p) => bks.map((b) => p.buckets[b])));
    const first = pts[0], last = pts[pts.length - 1];
    const diff = last.over30 - first.over30;
    const title = last.over30 === 0 ? "Nothing is more than 30 days past due" : `${A.money0(last.over30)} is more than 30 days past due, ${diff === 0 ? "unchanged since" : `${diff > 0 ? "up" : "down"} ${A.money0(Math.abs(diff))} from`} ${dayLabel(first.d)}`;
    const tiles = bks.map((b) => {
      const v = last.buckets[b], hot = b !== "1-30" && v > 0;
      const poly = pts.map((p) => `${(xOf(p) * 100).toFixed(2)},${((1 - p.buckets[b] / max) * 90 + 5).toFixed(2)}`).join(" ");
      const ly = (1 - v / max) * 90 + 5;
      return `<figure class="sm an-sm"><figcaption class="sm__name">${b} days past due</figcaption>
        <div class="an-ln an-ln--sm"><svg viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true" focusable="false"><polyline class="an-ln__line an-ln__line--data" points="${poly}"/></svg><span class="an-ln__dot${hot ? " is-attention" : ""}" style="left:100%;top:${ly.toFixed(2)}%"></span></div>
        <div class="sm__total${hot ? " is-attention" : ""}">${A.money0(v)}<span> now</span></div></figure>`;
    }).join("");
    const text = `Past-due amounts by bucket from ${A.longDate(first.d)} to ${A.longDate(last.d)}, same scale. ${bks.map((b) => `${b} days: ${A.money(first.buckets[b])} to ${A.money(last.buckets[b])}`).join("; ")}.`;
    return `<section class="section"><div class="surface">${chartHead(title, `Open AR by days past due, weekly points and today, all four on one scale. Highlighted dots mark buckets older than 30 days that are not empty.`)}
      <div class="an-smgrid" role="img" aria-label="${esc(text)}">${tiles}</div></div></section>`;
  }

  // ---- dense tables ------------------------------------------------------------------------------------------------------------
  function tables(M, monthly) {
    const m = monthly.slice(-12);
    const mt = LL.ui.table([
      { label: "As of", cls: "nowrap", html: (p) => A.longDate(p.d) }, { label: "Open AR ($)", num: true, html: (p) => A.money(p.ar).slice(1) }, { label: "Current AR ($)", num: true, html: (p) => A.money(p.cur).slice(1) },
      { label: "Invoiced, 90 days ($)", num: true, html: (p) => A.money(p.bill90).slice(1) }, { label: "DSO (days)", num: true, html: (p) => (p.dso == null ? "" : d1(p.dso)) },
      { label: "Best possible DSO (days)", num: true, html: (p) => (p.bpdso == null ? "" : d1(p.bpdso)) }, { label: "CEI (%)", num: true, html: (p) => (p.cei == null ? "" : p.cei.toFixed(1)) },
      { label: "Over 30 days past due ($)", num: true, html: (p) => A.money(p.over30).slice(1) },
    ], m);
    const owner = (c) => {
      if (M.invById[c.item]) return M.custName(M.invById[c.item].customer);
      const k = M.contractById[c.item]; if (k) return M.custName(k.customer);
      const p = M.payments.find((x) => x.payment_id === c.item); if (p) return M.custName(p.customer);
      const k2 = M.contractById[c.item.split("-")[0]]; return k2 ? M.custName(k2.customer) : "";
    };
    const open = M.T.clocks.filter((c) => c.days === "open").map((c) => Object.assign({ age: A.dayDiff(c.start, M.today) }, c)).sort((a, b) => b.age - a.age).slice(0, 12);
    const ot = LL.ui.table([
      { label: "Stage", html: (c) => esc(stageName(c.stage)) }, { label: "Item", html: (c) => esc(c.item) }, { label: "Customer", html: (c) => esc(owner(c)) },
      { label: "Started", cls: "nowrap", html: (c) => A.longDate(c.start) }, { label: "Days open", num: true, html: (c) => `${c.age > 30 ? `<span class="is-attention">${c.age}</span>` : c.age}` },
    ], open, { emptyTitle: "Nothing is waiting", emptyBody: "Every clock the engine started has stopped." });
    return `<section class="section"><div class="section__head"><h2 class="section__title">Collection metrics by date</h2><span class="section__note">Month-ends and today, replayed from the engine</span></div><div class="surface surface--flush">${mt}</div></section>
      <section class="section"><div class="section__head"><h2 class="section__title">Work still waiting</h2><span class="section__note">Open stage clocks, oldest first</span></div><div class="surface surface--flush">${ot}</div></section>`;
  }

  // ---- 0. cycle time and throughput (clocks + payments, period-aware) -------------------------------------------------------
  // Only counts, sums, medians and percentiles over the engine's clocks / payments / flow tables.
  const pct = (xs, p) => { if (!xs.length) return null; const a = xs.slice().sort((x, y) => x - y), i = (a.length - 1) * p, lo = Math.floor(i), hi = Math.ceil(i); return a[lo] + (a[hi] - a[lo]) * (i - lo); };
  const fd = (v) => (v == null ? "n/a" : Number.isInteger(v) ? String(v) : v.toFixed(1));
  const mon3 = (m) => A.monthName(m).slice(0, 3);
  function cycleSection(M) {
    const today = M.today, key = LL.anPeriod, start = periodStart(key, today);
    const len = Math.max(7, A.dayDiff(start, today)), pStart = A.addDays(start, -len);
    const priorName = key === "ytd" ? `the prior ${len} days` : `the prior ${key === "6m" ? 6 : 3} months`;
    const clk = M.T.clocks.filter((c) => isStage(c.stage, "days to pay"));
    const mk = (c) => { const inv = M.invById[c.item]; return { item: c.item, start: c.start, end: c.end, days: Number(c.days), terms: inv ? A.dayDiff(inv.invoice_date, inv.due_date) : 30 }; };
    const paid = clk.filter((c) => c.days !== "open" && c.end).map(mk);
    const apply = M.T.clocks.filter((c) => isStage(c.stage, "days to apply") && c.days !== "open" && c.end).map(mk);
    const inW = (d, lo, hi) => d > lo && d <= hi;
    const cash = (lo, hi) => A.sum(M.payments.filter((p) => inW(p.date, lo, hi)), (p) => A.cents(p.amount));
    const openAt = (d) => clk.filter((c) => c.start <= d && (c.days === "open" || !c.end || c.end > d)).length;
    const stat = (lo, hi) => {
      const ps = paid.filter((c) => inW(c.end, lo, hi)), ds = ps.map((c) => c.days), as = apply.filter((c) => inW(c.end, lo, hi)).map((c) => c.days), wk = (A.dayDiff(lo, hi) || 1) / 7;
      return { ps, n: ds.length, med: pct(ds, 0.5), p90: pct(ds, 0.9), perWk: ds.length / wk, cashWk: cash(lo, hi) / wk, an: as.length, aMed: pct(as, 0.5), aMean: as.length ? as.reduce((a, b) => a + b, 0) / as.length : null };
    };
    const cur = stat(start, today), pri = stat(pStart, start);
    // monthly points over the last 12 complete months. The month in progress is left out of trends,
    // so a half-finished month never reads as a collapse.
    const m12 = []; for (let m = A.shiftMonth(A.monthOf(today), -12); m < A.monthOf(today); m = A.nextMonth(m)) m12.push(m);
    const mrow = (m) => {
      const lo = A.addDays(m + "-01", -1), hi = A.monthEnd(m) < today ? A.monthEnd(m) : today, st = stat(lo, hi);
      return { m, d: hi, issued: clk.filter((c) => inW(c.start, lo, hi)).length, paid: st.n, med: st.med, p90: st.p90, perWk: st.perWk, cash: cash(lo, hi), aMed: st.aMed, aMean: st.aMean, wip: openAt(hi) };
    };
    const rows12 = m12.map(mrow);
    const sp = (k, name, fmt, bad) => { const s = rows12.filter((r) => r[k] != null).map((r) => ({ d: r.d, v: r[k] })); return s.length ? C.spark(s, { name, fmt, short: fmt, bad }) : ""; };
    const cmpT = (now, then, fmt, badWhen) => {
      if (now == null || then == null) return { text: `No earlier period to compare`, bad: false };
      const diff = Math.round((now - then) * 10) / 10;
      if (diff === 0) return { text: `No change vs ${priorName}`, bad: false };
      return { text: `${diff > 0 ? "\u25B2" : "\u25BC"} ${fmt(Math.abs(diff))} vs ${priorName}`, bad: badWhen === "up" ? diff > 0 : badWhen === "down" ? diff < 0 : false };
    };
    const sub = (t) => `<span class="an-kpi-sub">${esc(t)}</span>`;
    const dayF = (v) => fd(v) + (v === 1 ? " day" : " days");
    const flowRow = (k) => M.T.flow.find((r) => isStage(r.stage, k));
    const payFlow = flowRow("days to pay"), implied = payFlow && payFlow.implied_cycle_days !== "" ? Number(payFlow.implied_cycle_days) : null;
    const openInv = clk.filter((c) => c.days === "open").length, unapp = M.unappliedPayments.length;
    const bans = [
      C.ban({ label: "Invoice to cash, median days", value: fd(cur.med), cmp: cmpT(cur.med, pri.med, dayF, "up"), spark: sub(cur.p90 == null ? "No paid invoices in the period" : `p90 ${fd(cur.p90)} days, ${plural(cur.n, "invoice")} paid`) + sp("med", "Median invoice-to-cash days by month", fd, cur.med != null && pri.med != null && cur.med > pri.med) }),
      C.ban({ label: "Cash to applied, average days", value: cur.aMean == null ? "n/a" : cur.aMean.toFixed(1), cmp: cmpT(cur.aMean, pri.aMean, (v) => v.toFixed(1) + " days", "up"), spark: sub(cur.aMean == null ? "No payments applied in the period" : `Median ${fd(cur.aMed)} days, ${plural(cur.an, "payment")} applied`) + sp("aMean", "Average cash-to-applied days by month", (v) => v.toFixed(1), false) }),
      C.ban({ label: "Invoices paid per week", value: fd(Math.round(cur.perWk * 10) / 10), cmp: cmpT(cur.perWk, pri.perWk, (v) => fd(v), "down"), spark: sub(`${C.short(Math.round(cur.cashWk))} collected per week`) + sp("perWk", "Invoices paid per week by month", (v) => fd(Math.round(v * 10) / 10), cur.perWk < pri.perWk) }),
      C.ban({ label: "Work in process now", value: `${openInv}`, cmp: (() => { const c = cmpT(openInv, openAt(start), (v) => plural(v, "invoice"), "up"); return { text: c.text.replace(/vs .*/, `vs ${dayLabel(start)}`), bad: c.bad }; })(), spark: sub(`invoices awaiting cash. ${plural(unapp, "payment")} unapplied${implied == null ? "" : `. Little's Law wait ${fd(Math.round(implied))} days`}`) + sp("wip", "Invoices awaiting cash at each month-end", (v) => String(v), false) }),
    ];

    // months shown in the trend charts
    let tm = rows12.filter((r) => r.m >= A.monthOf(start)); if (tm.length < 3) tm = rows12.slice(-3);
    const xs = (r) => (tm.length === 1 ? 1 : tm.indexOf(r) / (tm.length - 1));
    const axisPts = tm.map((r) => ({ x: xs(r), d: r.d, lab: mon3(r.m) + (r.m.endsWith("-01") || r === tm[0] ? " " + r.m.slice(2, 4).replace(/^/, "'") : "") }));
    const line = (k) => tm.filter((r) => r[k] != null).map((r) => ({ x: xs(r), y: r[k] }));
    const from = (k, f) => { const r = tm.find((q) => q[k] != null); return r ? `from ${f(r[k])} in ${A.monthName(r.m)}` : ""; };
    const firstM = tm[0], lastM = tm[tm.length - 1], monthWord = (r) => A.monthName(r.m);
    const move = (a, b) => (a === b ? "held at" : b > a ? "rose from" : "fell from");

    // 2. throughput trend
    const full = tm.filter((r) => r.d === A.monthEnd(r.m)), endM = full.length >= 2 ? full[full.length - 1] : lastM;
    const fP = tm.find((r) => r.paid > 0) || firstM;
    const tTitle = endM.paid === fP.paid ? `Invoices paid held at ${endM.paid} a month since ${monthWord(fP)}, against ${endM.issued} issued in ${monthWord(endM)}` : `Invoices paid per month ${move(fP.paid, endM.paid)} ${fP.paid} to ${endM.paid} since ${monthWord(fP)}, against ${endM.issued} issued in ${monthWord(endM)}`;
    const tText = `Throughput by month, ${monthWord(firstM)} to ${monthWord(lastM)}. ${tm.map((r) => `${monthWord(r)}: ${r.issued} invoices issued, ${r.paid} paid, ${A.money0(r.cash)} collected`).join("; ")}.`;
    const tPanels = linePanel("Invoices per month", from("paid", String), [
      { pts: line("issued"), cls: "an-ln__line--ctx", dotCls: "is-ctx", label: "Issued", labelCls: "is-ctx" },
      { pts: line("paid"), cls: "an-ln__line--data", label: "Paid" },
    ], String) + linePanel("Dollars collected per month", from("cash", (v) => C.short(v)), [{ pts: line("cash"), cls: "an-ln__line--data", label: "Collected" }], (v) => C.short(v));
    const throughput = `<div class="surface">${chartHead(tTitle, `Invoices issued and invoices paid by calendar month, then cash received. Complete months only; ${esc(A.monthName(A.monthOf(today)))} is still in progress.`)}
      <div class="an-panels" role="img" aria-label="${esc(tText)}">${tPanels}${xAxis(axisPts, (p) => p.lab)}</div></div>`;

    // 4. distribution (unit histogram, 5-day bins)
    let dist;
    if (!cur.n) dist = `<div class="surface"><h2 class="chart-title">No invoice was paid in this period</h2><p class="chart-sub">The distribution appears once an invoice is paid in the period.</p></div>`;
    else {
      const ps = cur.ps.slice().sort((a, b) => a.days - b.days), late = ps.filter((c) => c.days > c.terms).length;
      const terms = Math.round(pct(ps.map((c) => c.terms), 0.5));
      const axisMax = Math.max(Math.ceil((Math.max(...ps.map((c) => c.days), terms) + 1) / 5) * 5, 40), nb = axisMax / 5;
      const bins = Array.from({ length: nb }, () => []);
      for (const c of ps) bins[c.days === 0 ? 0 : Math.ceil(c.days / 5) - 1].push(c);
      const mx = Math.max(...bins.map((b) => b.length)), bh = Math.max(3, Math.min(10, Math.floor(120 / mx)));
      const L = (v) => ((v / axisMax) * 100).toFixed(2);
      const cols = bins.map((b, i) => `<span class="an-dist__bin" style="width:${(100 / nb).toFixed(3)}%">${b.map((c) => `<i class="an-dist__u${c.days > c.terms ? " is-attention" : ""}" style="height:${bh}px"></i>`).join("")}</span>`).join("");
      const ticks = Array.from({ length: axisMax / 10 + 1 }, (_, i) => i * 10).filter((v) => v <= axisMax).map((v) => `<span class="an-ln__tick" style="left:${L(v)}%">${v}</span>`).join("");
      const dTitle = late ? `${late} of ${plural(cur.n, "invoice")} paid after terms; the median took ${fd(cur.med)} days and the slowest 10% ${Math.floor(cur.p90)}+` : `All ${plural(cur.n, "invoice")} paid within terms; the median took ${fd(cur.med)} days`;
      const dText = `Distribution of days from invoice to first cash for ${plural(cur.n, "invoice")} paid in the period. Median ${fd(cur.med)} days, 90th percentile ${fd(cur.p90)} days, terms ${terms} days. ${late} paid after terms. Counts by 5-day bin: ${bins.map((b, i) => `${i * 5 + 1}-${i * 5 + 5} days ${b.length}`).filter((t) => !/ 0$/.test(t)).join(", ")}.`;
      dist = `<div class="surface">${chartHead(dTitle, `One block per invoice paid in the period, in 5-day groups of days from invoice to first cash. Highlighted blocks were paid after terms.`)}
        <div class="an-dist" role="img" aria-label="${esc(dText)}">
          <div class="an-dist__lbls" aria-hidden="true">
            <span class="an-dist__lbl" style="left:${L(cur.med)}%;top:0">Median ${esc(fd(cur.med))}</span>
            <span class="an-dist__lbl is-ctx" style="left:${L(cur.p90)}%;top:50%">p90 ${esc(fd(cur.p90))}</span>
            <span class="an-dist__lbl is-terms" style="left:${L(terms)}%;top:100%">Terms ${terms}</span></div>
          <div class="an-dist__plot" aria-hidden="true">${cols}
            <span class="an-dist__mark is-terms" style="left:${L(terms)}%"></span><span class="an-dist__mark is-p50" style="left:${L(cur.med)}%"></span><span class="an-dist__mark is-p90" style="left:${L(cur.p90)}%"></span></div>
          <div class="an-ln an-ln--axis an-dist__axis" aria-hidden="true">${ticks}</div></div></div>`;
    }

    // 5. per-stage table
    const names = []; for (const c of M.T.clocks) if (!names.includes(c.stage)) names.push(c.stage);
    const srows = names.map((st) => {
      const all = M.T.clocks.filter((c) => c.stage === st), done = all.filter((c) => c.days !== "open" && c.end && inW(c.end, start, today)).map((c) => Number(c.days));
      const fr = M.T.flow.find((r) => r.stage === st);
      return { st, n: done.length, perWk: done.length / (len / 7), med: pct(done, 0.5), p90: pct(done, 0.9), avg: done.length ? done.reduce((a, b) => a + b, 0) / done.length : null, wip: all.filter((c) => c.days === "open").length, imp: fr && fr.implied_cycle_days !== "" ? Number(fr.implied_cycle_days) : null };
    });
    const slow = srows.filter((r) => r.n && r.med != null).sort((a, b) => b.med - a.med)[0];
    const sTitle = slow ? `${stageName(slow.st)} is the slowest stage at a median of ${fd(slow.med)} days; ${plural(srows.reduce((a, r) => a + r.wip, 0), "item")} wait across all stages now` : "No stage completed any work in this period";
    const sText = `Per-stage cycle time for the period: ${srows.map((r) => `${stageName(r.st)}, ${r.n} completed, median ${fd(r.med)} days, ${r.wip} waiting`).join("; ")}.`;
    const dash = (v, f) => (v == null ? "\u2013" : f(v));
    const cols5 = [
      { label: "Stage", cls: "wrap", html: (r) => `<b>${esc(stageName(r.st))}</b><br><span class="muted">${esc(stageSub(r.st))}</span>` },
      { label: "Completed in period", num: true, html: (r) => String(r.n) }, { label: "Per week", num: true, html: (r) => r.perWk.toFixed(1) },
      { label: "Median (days)", num: true, html: (r) => dash(r.med, fd) }, { label: "p90 (days)", num: true, html: (r) => dash(r.p90, fd) }, { label: "Average (days)", num: true, html: (r) => dash(r.avg, (v) => v.toFixed(1)) },
      { label: "WIP now", num: true, html: (r) => String(r.wip) }, { label: "Implied wait (days)", num: true, html: (r) => dash(r.imp, (v) => v.toFixed(1)) },
    ];
    const stages = `<div class="surface"><h2 class="chart-title">${esc(sTitle)}</h2><p class="chart-sub">Every clock the engine runs, completed between ${esc(A.longDate(start))} and ${esc(A.longDate(today))}. WIP now and implied wait (Little's Law) are as of today, not limited to the period.</p></div>
      <div class="surface surface--flush an-attach an-dense" role="group" aria-label="${esc(sText)}">${LL.ui.table(cols5, srows)}</div>`;

    return { medBan: bans[0], throughput, dist, stages };
  }

  LL.anBlocks = { behavior, application };

  // ---- the year slider: replay the whole page as of any month-end ------------------------------------------------------------------
  const models = new Map();
  function modelAt(d) {
    const k = d + "|" + userKey(d);
    if (models.has(k)) return models.get(k);
    const sc = A.buildScenario(LL.company, LL.state.user, d);
    const out = LL.run(sc, d);
    const m = out.ok ? A.model(out, sc, d) : null;
    models.set(k, m);
    return m;
  }
  // month-ends from the first full month, then today
  function stops(today) {
    const first = LL.company.events.map((e) => e.date).sort()[0];
    const out = [];
    for (let m = A.nextMonth(A.monthOf(first)); A.monthEnd(m) < today; m = A.nextMonth(m)) out.push(A.monthEnd(m));
    out.push(today);
    return out;
  }
  LL.anAsOf = LL.anAsOf || null; // null = today
  const asOfLabel = (d, today) => (d === today ? `Today, ${A.longDate(d)}` : A.longDate(d));
  function yearPlane(today, at) {
    const st = stops(today), i = Math.max(0, st.indexOf(at));
    const playing = LL.anPlay && LL.anPlay.on;
    const ticks = st.map((d, n) => (n === 0 || n === st.length - 1 || n % 3 === 0 ? `<span class="yr__tick" style="left:${((n / Math.max(1, st.length - 1)) * 100).toFixed(2)}%">${esc(d === today ? "Today" : A.monthName(A.monthOf(d)).slice(0, 3))}</span>` : "")).join("");
    return `<section class="today-plane yr" aria-label="Replay the year">
      <div class="today-plane__text yr__text"><span class="today-plane__label">Analytics as of</span>
        <span class="today-plane__date" id="yr-label">${esc(asOfLabel(at, today))}</span>
        <span class="today-plane__note">Drag to replay the engine at any month-end. Every number and chart below is recomputed as of that day.</span></div>
      <div class="yr__ctl"><div class="yr__track"><label class="sr-only" for="yr-range">Analytics as of</label>
        <input type="range" id="yr-range" min="0" max="${st.length - 1}" step="1" value="${i}" data-dates="${esc(st.join(","))}" aria-valuetext="${esc(asOfLabel(at, today))}">
        <div class="yr__ticks" aria-hidden="true">${ticks}</div></div>
        <div class="btn-row"><button class="btn btn--primary" type="button" data-act="anPlayYear" aria-pressed="${playing ? "true" : "false"}">${playing ? "Stop" : "Play the year"}</button>
        ${at !== today ? `<button class="btn btn--secondary" type="button" data-act="anToday">Back to today</button>` : ""}</div></div>
    </section>`;
  }
  function bindYear(root) {
    const r = root.querySelector("#yr-range");
    if (!r) return;
    const dates = r.dataset.dates.split(","), today = LL.M.today;
    r.addEventListener("input", () => { const d = dates[Number(r.value)]; root.querySelector("#yr-label").textContent = asOfLabel(d, today); });
    r.addEventListener("change", () => { const d = dates[Number(r.value)]; LL.anAsOf = d === today ? null : d; LL._noScroll = true; LL.render(); LL._noScroll = false; const again = document.getElementById("yr-range"); if (again) again.focus(); });
  }
  LL.act.anToday = () => { LL.anAsOf = null; if (LL.anPlay) LL.anPlay.on = false; LL.render(); };
  LL.act.anPlayYear = function () {
    if (LL.anPlay && LL.anPlay.on) { LL.anPlay.on = false; LL.render(); return; }
    const st = stops(LL.M.today);
    let n = LL.anAsOf && st.indexOf(LL.anAsOf) >= 0 && LL.anAsOf !== st[st.length - 1] ? st.indexOf(LL.anAsOf) : 0;
    LL.anPlay = { on: true };
    const step = () => {
      if (!LL.anPlay.on || LL.route().name !== "analytics") { LL.anPlay.on = false; return; }
      const d = st[n];
      LL.anAsOf = d === LL.M.today ? null : d;
      if (n === st.length - 1) LL.anPlay.on = false;
      LL.render();
      n++;
      if (LL.anPlay.on) setTimeout(step, 900);
    };
    step();
  };

  // ---- usage trends: four numbers, the meters, and who the usage comes from ------------------------------------------------
  const pctText = (v) => `${v > 0 ? "+" : ""}${Math.round(v * 100)}%`;
  function usagePage(M) {
    const u = A.usage(M);
    if (!u.last) return LL.ui.empty("No closed month yet", "Usage trends start once the first month is closed.");
    const mon = (m) => A.monthName(m), ends = u.months.map((m) => ({ d: A.monthEnd(m), m }));
    const top = u.customers[0], topShare = u.revenue ? Math.round((top.now / u.revenue) * 100) : 0;
    const bans = [
      C.ban({ label: `Usage revenue in ${mon(u.last)}`, value: A.money0(u.revenue), cmp: u.prev ? C.compare(u.revenue, u.all(u.prev), A.monthEnd(u.prev), C.short) : { text: "No earlier month to compare" }, spark: C.spark(ends.map((e) => ({ d: e.d, v: u.all(e.m) })), { name: "Usage revenue by month", fmt: A.money, short: C.short }) }),
      C.ban({ label: "Share of all revenue", value: u.share == null ? "n/a" : Math.round(u.share * 100) + "%", cmp: { text: `The rest is subscriptions, data and services` } }),
      C.ban({ label: "Growth from the same customers", value: u.growth == null ? "n/a" : pctText(u.growth), cmp: { text: u.then ? `${plural(u.same.length, "customer")}, ${mon(u.then)} to ${mon(u.last)}`: "Needs three months of history", bad: u.growth != null && u.growth < 0 } }),
      C.ban({ label: "Metered but not being paid for", value: A.money0(u.unbilled), href: "#/metering", cmp: { text: u.toWork ? `${plural(u.toWork, "item")} to work in Metering` : "Nothing waiting", bad: u.unbilled > 0 } }),
    ].map((x) => `<div class="col-3">${x}</div>`).join("");

    // one small chart per meter, each on its own scale because the units differ
    const show = u.months.slice(-12), W = 150, H = 48, bw = Math.min(18, (W - 8) / show.length - 3);
    const meters = Object.keys(u.volume).map((k) => {
      const days = (m) => (k === "storage_gb" ? Number(A.monthEnd(m).slice(8, 10)) : 1);
      const vals = show.map((m) => (u.volume[k][m] || 0) / days(m));
      return { k, vals, now: vals[vals.length - 1], then: vals.length > 3 ? vals[vals.length - 4] : 0 };
    }).filter((r) => r.vals.some((v) => v)).sort((a, b) => (b.then ? b.now / b.then : 0) - (a.then ? a.now / a.then : 0));
    const n0 = (v) => Math.round(v).toLocaleString("en-US");
    const tiles = meters.map((r) => {
      const max = Math.max(...r.vals), [label, unit] = LL.meterName(r.k), slot = (W - 8) / show.length;
      const bars = r.vals.map((v, i) => { const h = v ? Math.max(1.5, (v / max) * (H - 4)) : 0; return `<rect class="sm__bar${i === show.length - 1 ? " is-now" : ""}" x="${(4 + i * slot).toFixed(1)}" y="${(H - 1 - h).toFixed(1)}" width="${bw.toFixed(1)}" height="${h.toFixed(1)}"/>`; }).join("");
      const tick = (i) => `<span class="sm__tick" style="left:${(((4 + i * slot + bw / 2) / W) * 100).toFixed(1)}%">${mon(show[i]).slice(0, 3)}</span>`;
      const text = `${label} by month: ${show.map((m, i) => `${mon(m)} ${n0(r.vals[i])}`).join(", ")}.`;
      return `<figure class="sm"><figcaption class="sm__name">${esc(label)}</figcaption><svg viewBox="0 0 ${W} ${H}" width="100%" preserveAspectRatio="none" role="img" aria-label="${esc(text)}"><line class="sm__base" x1="0" x2="${W}" y1="${H - 0.5}" y2="${H - 0.5}"/>${bars}</svg>
        <div class="sm__axis" aria-hidden="true">${tick(0)}${show.length > 1 ? tick(show.length - 1) : ""}</div>
        <div class="sm__total">${n0(r.now)}<span> ${esc(unit)}</span></div><div class="sm__note">${r.then ? `${pctText(r.now / r.then - 1)} since ${mon(show[show.length - 4])}` : "New in the last three months"}</div></figure>`;
    }).join("");
    const lead = meters.find((r) => r.then), leadG = lead ? lead.now / lead.then - 1 : 0;
    const mTitle = !lead ? "Billed volume by meter" : leadG > 0 ? `Fastest-growing meter: ${LL.meterName(lead.k)[0]}, up ${Math.round(leadG * 100)}% in three months` : "No meter has grown over the last three months";

    const table = LL.ui.table([
      { label: "Customer", html: (r) => `<a class="row-link" href="#/customers/${esc(r.id)}">${esc(M.custName(r.id))}</a>` },
      { label: `${mon(u.last)} usage`, num: true, html: (r) => A.money(r.now) },
      { label: "Share", num: true, html: (r) => (u.revenue ? Math.round((r.now / u.revenue) * 100) + "%" : "") },
      { label: u.then ? `Since ${mon(u.then)}` : "Change", num: true, html: (r) => (r.then ? pctText(r.now / r.then - 1) : u.then ? "New" : "") },
      { label: "Credit left today", num: true, html: (r) => (r.credits == null ? "" : r.credits ? A.money(r.credits) : "Used up") },
      { label: "By month", html: (r) => C.spark(ends.map((e, i) => ({ d: e.d, v: r.series[i] })), { name: `${M.custName(r.id)} usage revenue`, fmt: A.money, short: C.short }) },
    ], u.customers, {});
    return `<section class="grid" aria-label="Usage key numbers">${bans}</section>
      <section class="section"><div class="surface">${chartHead(mTitle, `Billed volume by month through ${esc(A.monthLabel(u.last))}. Each meter has its own scale.`)}<div class="smgrid">${tiles}</div></div></section>
      <section class="section"><div class="section__head"><h2 class="section__title">${esc(M.custName(top.id))} brings in ${topShare}% of usage revenue</h2><span class="section__note">Includes usage paid for with credits. Credit left counts usage not invoiced yet.</span></div><div class="surface surface--flush">${table}</div></section>`;
  }

  // ---- page --------------------------------------------------------------------------------------------------------------------------
  LL.views.analytics = {
    page(M0, route) {
      const at = LL.anAsOf && LL.anAsOf < M0.today ? LL.anAsOf : M0.today;
      const M = at === M0.today ? M0 : modelAt(at) || M0;
      const today = M.today;
      if (route && route.a === "usage") return { bind: bindYear, title: "Usage trends", eyebrow: "Usage and revenue", work: false, sub: "How much customers use, what it earns, and what isn't being paid for.", body: yearPlane(M0.today, today) + usagePage(M) };
      const monthly = monthlyPoints(today);
      const cy = cycle(M);
      const prior = monthly.find((p) => p.d === C.priorMonthEnd(today));
      const ser = (k) => monthly.filter((p) => p[k] != null).map((p) => ({ d: p.d, v: p[k] }));
      const cur = monthly.length ? monthly[monthly.length - 1] : null;
      const ceiPts = monthly.filter((p) => p.cei != null), ceiNow = ceiPts[ceiPts.length - 1], ceiPrev = ceiPts[ceiPts.length - 2];
      const cmp = (k, fmt, bad) => (cur && cur[k] != null && prior && prior[k] != null ? C.compare(cur[k], prior[k], prior.d, fmt, bad) : { text: "No earlier month to compare", bad: false });
      const bans = cur ? [
        C.ban({ label: "Days from invoice to first cash", value: cur.avgPay == null ? "n/a" : d1(cur.avgPay), cmp: cmp("avgPay", (v) => d1(v) + " days", "up"), spark: ser("avgPay").length ? C.spark(ser("avgPay"), { name: "Days to first cash", fmt: d1, short: d1 }) : "" }),
        C.ban({ label: "DSO (days)", value: cur.dso == null ? "n/a" : d1(cur.dso), cmp: cmp("dso", (v) => d1(v) + " days", "up"), spark: ser("dso").length ? C.spark(ser("dso"), { name: "DSO in days", fmt: d1, short: d1 }) : "" }),
        C.ban({ label: "Collection effectiveness", value: ceiNow ? ceiNow.cei.toFixed(0) + "%" : "n/a", cmp: ceiNow && ceiPrev ? C.compare(ceiNow.cei, ceiPrev.cei, ceiPrev.d, (v) => v.toFixed(0) + " points", "down") : { text: ceiNow ? "Month ended " + dayLabel(ceiNow.d) : "No earlier month to compare", bad: false }, spark: ser("cei").length ? C.spark(ser("cei"), { name: "Collection effectiveness, percent", fmt: (v) => v.toFixed(0) + "%", short: (v) => v.toFixed(0) + "%" }) : "" }),
        C.ban({ label: "More than 30 days past due", value: A.money0(cur.over30), href: "#/collections", cmp: cmp("over30", (v) => C.short(v), "up"), spark: C.spark(ser("over30"), { name: "More than 30 days past due", fmt: A.money, short: C.short, bad: cur.over30 > 0 }) }),
      ] : [];
      const cs = cycleSection(M);
      // One period control, one row of numbers, four stories. Detail tables sit behind a toggle.
      const four = bans.length ? [bans[1], cs.medBan, bans[2], bans[3]].map((x) => `<div class="col-3">${x}</div>`).join("") : "";
      const tr = trends(M, monthly);
      const body = yearPlane(M0.today, today) + `
        <div class="section__head an-period"><span class="section__note">Trend period</span>${chips()}</div>
        <section class="grid" aria-label="Key numbers">${four}</section>
        ${cy.html}
        ${tr.html}
        <details class="an-detail" id="cycle-throughput"><summary>Payment timing, throughput and targets</summary>
          <section>${cs.dist}</section>
          <section class="section">${cs.throughput}</section>
          ${tr.targets}
        </details>
        <details class="an-detail"><summary>Detail tables</summary>
          <p class="chart-sub">Stage clocks, past-due buckets, month-end metrics and open work, straight from the engine's tables.</p>
          <div class="section">${cs.stages}</div>
          ${collections(M)}
          ${tables(M, monthly)}
        </details>`;
      return { bind: bindYear, title: "Cash cycle", work: false, sub: "Where the days go between billing a customer and applying their cash.", body };
    },
  };
})();
