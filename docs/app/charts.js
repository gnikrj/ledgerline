// Ledgerline console: charts. Inline SVG and CSS bars, no libraries. Tufte rules: no borders,
// fills, gridlines or legends; direct labels; gray for context, the accent for the one thing that matters.
// Styling comes from the --chart-* tokens in app.css.
(function () {
  "use strict";
  const LL = window.LL, A = LL.A, esc = LL.esc;
  const C = (LL.charts = {});

  // ---- history: replay the engine at earlier dates (cached) -------------------------------------
  const cache = new Map();
  function userKey(d) { return JSON.stringify(LL.state.user.filter((u) => u.ev.date <= d).map((u) => u.ev)); }
  function snapshot(d) {
    const k = d + "|" + userKey(d);
    if (cache.has(k)) return cache.get(k);
    const sc = A.buildScenario(LL.company, LL.state.user, d);
    const out = LL.run(sc, d);
    const m = out.ok ? A.model(out, sc, d) : null;
    const v = m && { d, openAR: m.openAR, dso: m.dso, deferred: m.deferred, unapplied: m.unapplied, unbilled: m.unbilled };
    cache.set(k, v);
    return v;
  }
  // Dates: month-ends before today, plus weekly points back from today (at most ~10 weeks).
  C.history = function (today) {
    const first = LL.company.events.map((e) => e.date).sort()[0];
    const set = new Set([today]);
    for (let n = 1; n <= 10; n++) { const d = A.addDays(today, -7 * n); if (d >= A.addDays(first, 20)) set.add(d); }
    for (let m = A.monthOf(first); A.monthEnd(m) < today; m = A.nextMonth(m)) set.add(A.monthEnd(m));
    return [...set].sort().map(snapshot).filter(Boolean);
  };
  C.priorMonthEnd = (today) => { const m = A.monthOf(today); const d = A.addDays(m + "-01", -1); return d; };

  // ---- sparkline: a word-sized trend line, end dot, end value ------------------------------------
  // series: [{d, v}], fmt(v) -> string, name: what it is (for the tooltip and the text equivalent)
  C.spark = function (series, o) {
    const w = 132, h = 34, padL = 3, padR = 52, padT = 6, padB = 6;
    if (!series.length) return "";
    const vs = series.map((p) => p.v);
    const lo = Math.min(...vs), hi = Math.max(...vs), span = hi - lo || 1;
    const x = (i) => padL + (series.length === 1 ? 0 : (i * (w - padL - padR)) / (series.length - 1));
    const y = (v) => (hi === lo ? h / 2 : padT + (1 - (v - lo) / span) * (h - padT - padB));
    const pts = series.map((p, i) => `${x(i).toFixed(1)},${y(p.v).toFixed(1)}`).join(" ");
    const last = series[series.length - 1], lx = x(series.length - 1), ly = y(last.v);
    const first = series[0];
    const text = `${o.name}: ${o.fmt(last.v)} on ${A.longDate(last.d)}, from ${o.fmt(first.v)} on ${A.longDate(first.d)}.`;
    const tip = JSON.stringify(series.map((p, i) => [x(i), `${A.longDate(p.d)}: ${o.fmt(p.v)}`]));
    return `<svg class="spark" viewBox="0 0 ${w} ${h}" width="${w}" height="${h}" role="img" aria-label="${esc(text)}" data-spark='${esc(tip)}' data-spark-name="${esc(o.name)}">
      <polyline class="spark__line" points="${pts}"/>
      <circle class="spark__dot${o.bad ? " is-attention" : ""}" cx="${lx.toFixed(1)}" cy="${ly.toFixed(1)}" r="3"/>
      <text class="spark__label" x="${(lx + 7).toFixed(1)}" y="${(ly + 4).toFixed(1)}">${esc(o.short ? o.short(last.v) : o.fmt(last.v))}</text></svg>`;
  };

  // a floating one-line tooltip for sparklines
  let tip = null;
  document.addEventListener("mousemove", (e) => {
    const svg = e.target.closest && e.target.closest("[data-spark]");
    if (!svg) { if (tip) tip.hidden = true; return; }
    if (!tip) { tip = document.createElement("div"); tip.className = "tooltip"; tip.setAttribute("role", "tooltip"); document.body.appendChild(tip); }
    const pts = JSON.parse(svg.dataset.spark), r = svg.getBoundingClientRect(), vb = svg.viewBox.baseVal;
    const px = ((e.clientX - r.left) / r.width) * vb.width;
    let best = 0; pts.forEach((p, i) => { if (Math.abs(p[0] - px) < Math.abs(pts[best][0] - px)) best = i; });
    tip.textContent = `${pts[best][1]}  (${svg.dataset.sparkName})`;
    tip.hidden = false; tip.style.left = Math.min(e.clientX + 12, window.innerWidth - 300) + "px"; tip.style.top = e.clientY + 16 + "px";
  });

  // ---- BAN: big number, comparison, sparkline --------------------------------------------------------
  // cmp: {text, bad}
  C.ban = function (o) {
    return `<${o.href ? "a" : "div"} class="kpi${o.href ? " kpi--link" : ""}" ${o.href ? `href="${esc(o.href)}"` : ""}>
      <span class="kpi__label">${esc(o.label)}</span>
      <span class="kpi__value">${esc(o.value)}</span>
      <span class="kpi__cmp${o.cmp && o.cmp.bad ? " is-attention" : ""}">${o.cmp ? esc(o.cmp.text) : "&nbsp;"}</span>
      ${o.spark || ""}
    </${o.href ? "a" : "div"}>`;
  };
  // comparison text: "▲ $4.2K vs Feb 28", flagged only if it moved the wrong way
  C.compare = function (now, then, thenDate, fmt, badWhen) {
    if (then == null || now == null) return { text: "No earlier month to compare", bad: false };
    const diff = now - then;
    if (diff === 0) return { text: `No change vs ${A.longDate(thenDate).replace(/, \d+$/, "")}`, bad: false };
    const up = diff > 0;
    return { text: `${up ? "▲" : "▼"} ${fmt(Math.abs(diff))} vs ${A.longDate(thenDate).replace(/, \d+$/, "")}`, bad: badWhen === "up" ? up : badWhen === "down" ? !up : false };
  };
  C.short = (c) => { const v = Math.abs(c) / 100; const s = v >= 1e6 ? (v / 1e6).toFixed(2) + "M" : v >= 1e3 ? (v / 1e3).toFixed(v >= 1e5 ? 0 : 1) + "K" : v.toFixed(0); return (c < 0 ? "-$" : "$") + s; };

  // ---- bullet graph (Few): value bar, target tick, qualitative gray bands -------------------------------------
  // o: {label, value, target, max, bands:[from,to...] as fractions of max, fmt, goodWhen:'high'|'low', note}
  C.bullet = function (o) {
    const pct = (v) => Math.max(0, Math.min(100, (v / o.max) * 100));
    const good = o.goodWhen === "low" ? o.value <= o.target : o.value >= o.target;
    const bands = (o.bands || [0.5, 0.8, 1]).map((b, i, a) => `<span class="bullet__band bullet__band--${i}" style="left:${i ? a[i - 1] * 100 : 0}%;width:${(b - (i ? a[i - 1] : 0)) * 100}%"></span>`).join("");
    const text = `${o.label}: ${o.fmt(o.value)}. Target (illustrative): ${o.fmt(o.target)}. ${good ? "Meets target." : "Misses target."}`;
    return `<div class="bullet" role="img" aria-label="${esc(text)}">
      <div class="bullet__head"><span class="bullet__label">${esc(o.label)}</span><span class="bullet__value${good ? "" : " is-attention"}">${esc(o.fmt(o.value))}</span></div>
      <div class="bullet__track">${bands}<span class="bullet__bar${good ? "" : " is-attention"}" style="width:${pct(o.value)}%"></span><span class="bullet__target" style="left:${pct(o.target)}%"></span></div>
      <div class="bullet__note">target (illustrative): ${esc(o.fmt(o.target))}${o.note ? " &middot; " + esc(o.note) : ""}</div></div>`;
  };

  // ---- direct-labeled horizontal bars (aging). Each row is a link: click filters the invoice list. ----------------------
  C.agingBars = function (M) {
    const total = A.sum(Object.values(M.bucketTotals), (x) => x);
    const max = Math.max(1, ...Object.values(M.bucketTotals));
    const rows = Object.entries(M.bucketTotals).map(([b, v]) => {
      const pct = total ? Math.round((v / total) * 100) : 0;
      const hot = b === "31-60" || b === "61-90" || b === "90+";
      return `<a class="hbar" href="#/invoices?bucket=${encodeURIComponent(b)}" aria-label="${esc(`${b === "Current" ? "Current" : b + " days past due"}: ${A.money(v)}, ${pct} percent of open AR. Show these invoices.`)}">
        <span class="hbar__label">${b === "Current" ? "Current" : b + " days"}</span>
        <span class="hbar__track"><span class="hbar__fill${hot && v > 0 ? " is-attention" : ""}" style="width:${(v / max) * 100}%"></span></span>
        <span class="hbar__value">${A.money(v)}</span><span class="hbar__pct">${pct}%</span></a>`;
    }).join("");
    return `<div class="hbars">${rows}</div>`;
  };

  // ---- small multiples: one tiny column chart per stream, all on one scale --------------------------------------------------
  C.smallMultiples = function (M) {
    const months = M.months.map((m) => m.month);
    const max = Math.max(1, ...A.STREAMS.flatMap(([acct]) => months.map((m) => (M.revByStream[acct] && M.revByStream[acct][m]) || 0)));
    // The svg holds only bars (they may stretch with the tile). Month labels are HTML, so they stay at the chart label token size.
    const w = 150, h = 48, bw = Math.floor((w - 8) / months.length) - 6;
    const tiles = A.STREAMS.map(([acct, name]) => {
      const vals = months.map((m) => (M.revByStream[acct] && M.revByStream[acct][m]) || 0);
      const total = A.sum(vals, (x) => x);
      const bars = vals.map((v, i) => {
        const bh = Math.max(v > 0 ? 1.5 : 0, (v / max) * (h - 4));
        const x = 4 + i * (bw + 6), openMonth = M.months[i].status !== "closed";
        return `<rect class="sm__bar${openMonth ? " is-open" : ""}" x="${x}" y="${h - 1 - bh}" width="${bw}" height="${bh}"/>`;
      }).join("");
      const step = Math.ceil(months.length / 4), axis = months.map((m, i) => (i % step && i !== months.length - 1) ? "" : `<span class="sm__tick" style="left:${(((4 + i * (bw + 6)) + bw / 2) / w * 100).toFixed(1)}%">${A.monthName(m).slice(0, 3)}</span>`).join("");
      const last = vals[vals.length - 1];
      const text = `${name} revenue: ${months.map((m, i) => `${A.monthName(m)} ${A.money(vals[i])}`).join(", ")}.`;
      return `<figure class="sm"><figcaption class="sm__name">${esc(name)}</figcaption>
        <svg viewBox="0 0 ${w} ${h}" width="100%" preserveAspectRatio="none" role="img" aria-label="${esc(text)}"><line class="sm__base" x1="0" x2="${w}" y1="${h - 0.5}" y2="${h - 0.5}"/>${bars}</svg>
        <div class="sm__axis" aria-hidden="true">${axis}</div>
        <div class="sm__total">${A.money(total)}<span> total</span></div>${last === 0 && total === 0 ? '<div class="sm__note">None yet</div>' : ""}</figure>`;
    }).join("");
    return `<div class="smgrid">${tiles}</div>`;
  };
})();
