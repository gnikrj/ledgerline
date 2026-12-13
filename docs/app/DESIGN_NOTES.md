# Console design notes

All visual decisions live in the `:root` token block at the top of `app.css`. Every rule below that block uses only those variables. Restyle by editing tokens.

## Direction

Calm, reduced, "Ive-era Apple" in spirit (inspired by only: no logos, names, icons or assets). Hierarchy comes from type size, weight and whitespace, not boxes. Details open in a slide-in drawer.

Density is split by screen type (NN/G: beauty must serve the work).

| Screen type | Screens | Class | Row height | Table text | Section gap |
|---|---|---|---|---|---|
| Story (airy) | Overview, Revenue, Analytics, Close, customer and contract detail, About | `.view--story` | `--row-h` 48px | 15px | 48px |
| Work (compact) | Customers, Contracts, Invoices and aging, Cash application, Collections, Event log, Controls | `.view--work` | 38px | 13px | 24px |

`.view--work` and `:root[data-density="compact"]` re-define `--row-h`, `--table-text`, `--section-gap`, `--cell-pad-x`. The Preferences control sets `data-density="compact"` to tighten story screens as well. Primary actions on a row are always visible, never behind hover or a menu.

## Tokens (app.css)

- Color (light and dark sets): `--color-canvas`, `--color-surface`, `--color-tint`, `--color-ink`, `--color-ink-inverse`, `--color-secondary`, `--color-hairline`, `--color-hairline-strong`, `--color-accent` (+ `-tint`), `--color-good`, `--color-bad` (+ tints), `--color-scrim`, `--color-topbar`, `--color-focus`, `--color-row-rule`. Dark follows the system, or is forced with `data-theme="dark"` / `"light"`.
- 60-30-10: canvas about 60%, surface and sidebar about 30%, the one accent at most 10% (attention items, over-30-day bars, the one worrying number).
- Type: `--font-sans`, `--font-mono`, `--text-xs/sm/base/lg/section/title/kpi`, `--weight-*`, `--leading-*`, `--tracking-*`.
- Spacing (8px base): `--space-1` to `--space-8` (4, 8, 12, 16, 24, 32, 48, 64).
- Geometry: `--radius-surface` 16px, `--radius-control`, `--radius-pill`, `--border-hairline`, `--border-control`, `--shadow-soft` (drawers, toasts, palette only), `--blur-bar`, `--focus-ring`.
- Layout: `--sidebar-w`, `--topbar-h`, `--content-max`, `--gutter`, `--drawer-w`, `--target` (32px minimum interactive size). 12-column grid: `.grid` with `.col-3/4/5/6/7/8/12`; stacks to one column on small screens, with the two most important numbers first in the markup.
- Motion: `--ease`, `--dur` (220ms). `prefers-reduced-motion` collapses all transitions.
- Density: `--row-h`, `--table-text`, `--section-gap`, `--cell-pad-x`.
- Charts: `--chart-ink`, `--chart-gray-1/2/3`, `--chart-accent`, `--chart-stroke` (1.5px), `--chart-stroke-fine` (1px), `--chart-dot-r`, `--chart-label-size`, `--chart-bar-h`, `--chart-band-h`.

## Components (reusable classes)

`.topbar`, `.sidebar` / `.nav`, `.page` / `.page__head` / `.crumbs`, `.section`, `.surface`, `.kpi` (BAN), `.btn` (`--primary` solid ink pill, `--secondary` text, `--quiet` outline, `--small`), `.table`, `.badge` (`--good/--bad/--attention`, always carries text), `.field` / `.input` / `.select` / `.checklist` / `.steps`, `.tabs`, `.chip` (filters, removable), `.drawer` + `.scrim`, `.toast`, `.popover`, `.palette`, `.empty`, `.notice`, `.list` (attention list), `.hbar` (aging bars), `.bullet`, `.sm` (small multiples), `.spark`, `.tooltip`, `.kbd`.

## Checklist (Figma's 7 principles, WCAG 2.2)

- Hierarchy: one clear job per screen; titles 32px/600 (21px on work screens), big numbers light weight.
- Progressive disclosure: invoice detail, dispute, write-off, match, draft email all open in a drawer.
- Consistency: one button set, one table, one badge, one toast.
- Contrast: see the table below. Every text pair is at least 4.5:1 and every control border at least 3:1 in both themes. Control borders use `--color-control-border`; `--color-hairline-strong` is only for baselines and underlines.
- Focus: the router focuses `#main` (tabindex -1) so screen readers announce a screen change. That focus draws no ring; every real control shows `--focus-ring` on `:focus-visible` only.
- Confirmation: no native dialogs. Reset turns into an inline "Reset everything? Yes, reset / Cancel" for 6 seconds.
- Amber is for dots, numbers and bars that need action. Containers, borders and links stay neutral.
- Accessibility: targets at least 32px; full keyboard use; visible focus ring token; drawers trap focus and close on Esc; icon-only controls carry aria-labels; pass/fail always has words as well as color; every chart has an `aria-label` text equivalent.
- Proximity and alignment: 12-column grid, shared gutters; KPI tiles, tables and headers snap to the same edges.
- Orientation: page title, breadcrumb on detail pages and in drawers, step counts on multi-step forms ("Step 1 of 2"), active item in the sidebar.
- Feedback: pressed and hover states on every control, an "Updating..." status while the engine re-runs, a success toast saying what changed, a separate toast for any control that caught something, and inline errors under the field that say what to fix.
- Copy: buttons start with a verb ("Record payment", "Close March", "Approve match"); never "Submit" or "OK".
- Familiar patterns: the company name returns to Overview; list screens have a filter or search; Ctrl/Cmd+K opens a command palette.
- Shortcuts: `g` then `o` Overview, `c` Customers, `t` Contracts, `i` Invoices, `a` Cash application, `l` Collections, `r` Revenue, `y` Analytics, `m` Close, `k` Controls, `e` Event log. `n` record a payment, `]` forward one day, `u` undo, `?` shortcut sheet, `Esc` closes a panel.

## Contrast (WCAG 2.2, computed from the tokens; tinted fills composited over the surface)

| Pair | Light | Dark | Need |
|---|---|---|---|
| ink on canvas / surface | 16.3 / 16.8 | 19.3 / 15.6 | 4.5 |
| secondary on canvas | 5.8 | 8.2 | 4.5 |
| secondary on surface | 6.0 | 6.6 | 4.5 |
| secondary on row-hover tint | 5.4 | 5.4 | 4.5 |
| secondary on active-nav tint | 5.3 | 7.3 | 4.5 |
| accent on canvas / surface | 5.0 / 5.2 | 10.2 / 8.3 | 4.5 |
| accent pill on accent tint | 4.6 | 6.4 | 4.5 |
| good pill on good tint | 4.5 | 6.5 | 4.5 |
| bad pill on bad tint | 5.0 | 4.9 | 4.5 |
| good / bad text on surface | 5.2 / 5.8 | 8.4 / 6.0 | 4.5 |
| primary button and toast text (inverse on ink) | 16.3 | 19.3 | 4.5 |
| focus ring on canvas / surface | 5.4 / 5.6 | 8.6 / 7.0 | 3 |
| control border on surface / canvas | 4.0 / 4.0 | 4.4 / 4.4 | 3 |

Changed to pass: light `--color-secondary` #6e6e73 to #636366 (it was 4.4 on the active-nav tint); new `--color-control-border` (the old hairline-strong gave 1.7:1 in light and 2.9:1 on the dark canvas). The good pill in light mode is the closest to the line (4.53).

## Charts and dashboards

Rules (Tufte, with Storytelling-with-Data titles; BANs and bullet graphs from the Big Book of Dashboards and Few):

- Maximize data-ink: no borders, fills, gridlines, legends, gradients, 3D, or pies. At most a faint baseline.
- Direct labels at the end of lines and bars. Sparklines show an end dot and the end value, nothing else.
- Gray for context. The single accent marks the one thing that needs action (bars more than 30 days past due, a worsening KPI, the unapplied cash dot).
- Titles state the takeaway as a sentence computed from the data ("$12,000 (37%) of open AR is more than 30 days past due"), with a quiet subtitle for what is plotted.
- KPI tiles are BANs with exactly three parts: the number, a comparison to the prior month-end (colored only when it moved the wrong way), and a sparkline. Sparklines come from replaying the engine at weekly and month-end `as_of` dates (cached by date and user events). Hovering a sparkline shows a one-line tooltip.
- Chart text never scales with a viewBox: sparkline svgs render 1:1, and small-multiple month labels are HTML positioned over the bars so they stay at `--chart-label-size`. Revenue by stream is a row of identical small multiples on one shared scale. Dashed bars are open months, because ratable revenue posts at close.
- Bullet graphs (DSO, share of AR that is current, AI auto-apply rate) show value, target tick and gray bands. Targets are in `playground/company.json` under `console.targets` and are labeled "target (illustrative)".
- Aging is five direct-labeled bars with amount and percent. Clicking one opens Invoices pre-filtered; active filters show as removable chips.
- Tables: no vertical rules, tabular figures, right-aligned numbers, units in the header and not repeated in cells. Row rules are off by default (`--color-row-rule: transparent`); set it to `var(--color-hairline)` for ruled rows. Hairlines under headers and at totals stay.
- Layout reads in a Z: the four BANs at top left, then needs-attention beside the aging story. Summary to detail.
- Every chart has a text equivalent in its `aria-label`.

Analytics (`views/analytics.js`, CSS in the `/* analytics */` block): data marks use `--color-data` (main series, current period) and `--color-data-2` (context), accent only for what needs action. Trend charts replay the engine at month-ends (and Sundays for past-due) with a cache, and share one period control (Last 3 / 6 months / Year to date). Charts hold lines in svg; dots and text are HTML so type never scales. CEI is shown for completed months only.

## Rough edges to refine

- Money on KPI tiles is shown in whole dollars so the large figures fit; every other place shows cents.
- Icons: none. Add line icons through the nav items if wanted.
- The sparkline x scale is by sample order, not by true date spacing.


## Palette: Warm stone (chosen 2026-12-12)

The first pass was black and white (Ive-era monochrome). It read as too minimal, so the palette moved to muted, warm, same-tone color. Layout, type and the one-accent rule are unchanged; only tokens changed.

| Token | Light | Dark | Use |
|---|---|---|---|
| --color-canvas | #f7f5f1 paper | #171512 | page background (~60%) |
| --color-surface | #ffffff | #211e1a | cards, tables (~30%) |
| --color-sidebar | #efebe4 stone | #1c1915 | sidebar |
| --color-ink | #26231f | #eee9e1 | primary text |
| --color-secondary | #645d55 | #a9a196 | labels, secondary text |
| --color-data | #3f5e7a ink blue | #8ea9c2 | current period, main series, bars |
| --color-data-2 | #8597a9 | #5d6f80 | prior period, comparison marks |
| --color-good | #5c6f40 olive | #a3b57f | pass, held, applied |
| --color-accent | #9c5229 clay | #e0956a | needs attention (≤10%) |
| --color-bad | #a84b3f rust | #e08377 | failed, does not tie |
| --color-focus | #3f5e7a | #8ea9c2 | keyboard focus ring |

Contrast (WCAG 2.2), lowest pairs after tuning: light secondary on the active nav item 4.98:1; accent on the sidebar 4.84:1; accent pill text 5.03:1; good pill 4.67:1; bad pill 4.87:1; data-2 marks vs surface 3.0:1 (non-text). Dark: every text pair is at or above 4.77:1; data-2 marks 3.2:1. All body and label text is at or above 4.5:1.


## Palette: Midnight (chosen 2026-12-12, replaces Warm stone)

Warm stone still felt off; the user wanted deep navy / midnight blue. Dark is the signature look; light is cool white with navy accents. Same token names, so nothing outside the token blocks changed.

| Token | Light | Dark (midnight) |
|---|---|---|
| canvas | #f7f9fb | #0d1430 |
| surface | #ffffff | #151d3d |
| sidebar | #edf1f6 | #0a1027 |
| ink | #1a2233 | #e9edf8 |
| secondary | #5a6478 | #a4adca |
| data | #1f3a5f navy | #8fb4f0 sky |
| data-2 (prior period) | #7f93ad | #5e70a6 |
| good | #2f6b4c | #7cc4a0 |
| accent (attention) | #a24a22 | #f0a866 |
| bad | #a8443a | #f08a80 |

Contrast: every text pair is at or above 4.7:1 in light (lowest: pills ~4.74, secondary on active nav 4.78) and 5.3:1 in dark; data-2 marks vs surface 3.1:1 light, ~3.2:1 dark.
