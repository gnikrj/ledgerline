# Ledgerline — design spec (v1)

An order-to-cash engine for SaaS and DaaS, written in Rust, built as a portfolio demo.
One command replays a set of scenarios from signed contract to applied cash, posts
revenue under ASC 606, tests every SOX control, and writes an audit evidence pack.

Reference point: Zuora (Billing + Revenue + Collect) is
the kind of end-to-end platform this models in miniature. Ledgerline does not compete with it;
it is a transparent reference model whose differentiators are:
1. Controls as code: the headline controls are enforced by the compiler, proven by
   compile-fail tests, and every run produces SOX evidence.
2. Flow metrics across hand-offs (stage clocks + Little's Law), not just DSO.
3. One append-only event log feeds billing, revenue, AR and every report, so
   everything ties by construction, and any past date can be replayed ("time travel").

All data is synthetic. USD only. Command line only.

---------------------------------------------------------------------------------
## 1. Crate layout

```
src/
  lib.rs          pub mod declarations
  money.rs        Money newtype over rust_decimal::Decimal (DONE)
  ledger.rs       accounts, balanced entries, append-only ledger, trial balance (DONE)
  scenario.rs     serde types for scenarios/*.json (section 3) + loader
  contract.rs     customers, contracts, lines; typestate Draft -> Active (credit check)
  usage.rs        usage metering (dedupe by event_id), periods, ClosedUsagePeriod, rating
  billing.rs      billing schedules, invoices (only from BillingSource), credit memos
  revenue.rs      ASC 606 subledger: obligations, allocation, recognition, modifications
  cash.rs         payments (apply-once by move + bank-feed dedupe), short-pays, unapplied
  collections.rs  aging, DSO, disputes, write-offs (SoD), allowance
  metrics.rs      stage clocks, Little's Law flow table
  controls.rs     RCM loader, control result collection
  engine.rs       replays one scenario's events in date order, wiring all of the above
  report.rs       writes the evidence pack (CSV + EVIDENCE.md)
  main.rs         CLI
tests/
  compile_fail/*.rs   + tests/compile_fail.rs (trybuild): proves "won't compile" claims
  scenarios.rs        runs every scenario and asserts its expected checks
scenarios/*.json
controls/rcm.csv
```

Dependencies already added: rust_decimal (serde-with-str), rust_decimal_macros, chrono (serde),
serde, serde_json, thiserror, csv; dev: trybuild. Add nothing heavy without reason.

---------------------------------------------------------------------------------
## 2. Accounting model

Accounts (ledger.rs `Account`):

| Account | Type | Used for |
|---|---|---|
| Cash | asset | payments received |
| AccountsReceivable | asset | invoiced, unpaid |
| UnbilledReceivable | asset | contract asset: earned, not yet invoiced (usage in arrears, commits) |
| DeductionsReceivable | asset | short-pays awaiting resolution |
| AllowanceForCreditLoss | contra-asset | reserve |
| DeferredRevenue | liability | contract liability: billed/paid in advance, not yet earned (incl. prepaid credits) |
| UnappliedCash | liability | cash received, not yet applied |
| SubscriptionRevenue, UsageRevenue, ServicesRevenue, DataLicenseRevenue, DataAccessRevenue, BreakageRevenue | revenue | |
| BadDebtExpense | expense | |

Postings:

| Event | Debit | Credit |
|---|---|---|
| Invoice for advance billing (subscription, data access, services, prepaid credits) | AR | DeferredRevenue |
| Invoice for arrears billing (usage, commit true-up) | AR | UnbilledReceivable |
| Recognize ratable / point-in-time revenue | DeferredRevenue | *Revenue |
| Recognize usage / commit revenue | UnbilledReceivable | UsageRevenue |
| Prepaid credits drawn down by usage | DeferredRevenue | UsageRevenue |
| Credits expire | DeferredRevenue | BreakageRevenue |
| Payment received | Cash | UnappliedCash |
| Payment applied | UnappliedCash | AR |
| Short-pay residual | DeductionsReceivable | AR |
| Dispute resolved as credit | *Revenue (contra, same stream) | DeductionsReceivable (or AR) |
| Provision | BadDebtExpense | AllowanceForCreditLoss |
| Write-off | AllowanceForCreditLoss | AR (or DeductionsReceivable) |

Note: contract assets/liabilities are tracked gross by account; netting per contract for
presentation is out of scope for v1 (say so in the README).

Rounding: money is cents, `RoundingStrategy::MidpointNearestEven`. Ratable schedules
compute cumulative-to-date = round(total × days_elapsed / term_days) and post the
difference from the prior cumulative amount, so the schedule always sums exactly to the
total (no penny drift). Term days are inclusive of start and end dates.

---------------------------------------------------------------------------------
## 3. Scenario file format (scenarios/*.json)

Every amount is a JSON string ("120000.00"); quantities are integers; dates are "YYYY-MM-DD".

```json
{
  "id": "S01",
  "title": "Annual prepaid subscription starting mid-month",
  "description": "Plain-English explanation of what this tests and why it matters.",
  "as_of": "2026-03-31",
  "customers": [
    { "id": "C1", "name": "Northwind Analytics", "credit_limit": "250000.00", "terms": "net 30" }
  ],
  "contracts": [
    {
      "id": "K1", "customer": "C1",
      "signed": "2026-01-15", "start": "2026-01-15", "end": "2027-01-14",
      "lines": [
        { "id": "L1", "kind": "subscription", "amount": "120000.00", "billing": "annual_in_advance" }
      ]
    }
  ],
  "events": [
    { "date": "2026-01-15", "type": "provision", "contract": "K1" },
    { "date": "2026-02-10", "type": "payment", "payment_id": "P1", "customer": "C1",
      "amount": "120000.00", "remittance": ["K1-L1-2026-01"] },
    { "date": "2026-01-31", "type": "close_period", "period": "2026-01" }
  ],
  "expected": [
    { "check": "account_balance", "account": "DeferredRevenue", "as_of": "2026-01-31", "value": "114410.96" },
    { "check": "account_balance", "account": "SubscriptionRevenue", "as_of": "2026-03-31", "value": "24986.30" }
  ]
}
```

### 3.1 Line kinds (`lines[].kind`)

| kind | required fields | billing | revenue |
|---|---|---|---|
| `subscription` | amount (for the whole term), billing: `annual_in_advance` \| `monthly_in_advance` | advance; monthly = amount ÷ months in term, invoiced on the 1st day of each service month (first invoice on start date) | ratable daily over the term |
| `usage` | metric, pricing | monthly in arrears, invoiced at close_period | as used (accrued to Unbilled at close_period) |
| `commit` | amount (monthly minimum), metric | monthly in arrears: bill max(commit, rated usage of that metric) at close_period; usage of that metric is NOT billed separately | max(commit, usage) at close_period |
| `prepaid_credits` | amount, expires (date) | invoiced on start date, in advance | drawn down by usage of the contract's usage lines (at rated price) instead of billing them, until exhausted; overage then bills normally; on `expires` remaining balance → BreakageRevenue (v1 policy: remote-likelihood method, recognized at expiry; document the judgment) |
| `services` | amount | invoiced on start date | point in time at `services_complete` event |
| `data_license` | amount | invoiced at `deliver_data` | point in time at `deliver_data` (license to a static dataset) |
| `data_access` | amount (whole term) | annual_in_advance | ratable daily over the term (ongoing access to a continuously updated feed) |

Optional on any line: `ssp` (standalone selling price) — when a contract has 2+ fixed-fee
lines with `ssp`, the fixed consideration is reallocated across them in proportion to SSP
(ASC 606 step 4). Usage/commit lines are excluded from reallocation (variable consideration
allocated entirely to the usage — the usage-based allocation exception). Billing amounts
do not change; only revenue allocation does.

### 3.2 Pricing (`usage` and `commit` lines; `pricing` object)
- `{ "type": "flat", "unit_price": "0.002" }`
- `{ "type": "tiered", "tiers": [ { "up_to": 1000000, "unit_price": "0.001" }, { "up_to": null, "unit_price": "0.0008" } ] }` — graduated per period (each tier's units at that tier's price).
- `{ "type": "peak_day", "unit_price": "40.00" }` — bill (max single-day quantity in the period) × unit_price.
Commit lines carry `pricing` too (to rate the usage counted against the commit).

Rated amounts round to cents once per invoice line.

### 3.3 Event types (`events[].type`)
Events are applied in date order; same-date ties keep file order.

| type | fields | effect |
|---|---|---|
| `provision` | contract | stamps provisioning time (clock); contract must be Active |
| `usage` | event_id, contract, metric, quantity | metered; duplicate event_id ignored and counted (control C-04); usage dated in a closed period is a cutoff exception: booked to the next open period and flagged (C-07) |
| `close_period` | period ("YYYY-MM") | closes usage periods for all contracts → rates & invoices usage/commit; posts revenue for the month for every obligation (ratable through month end); expires prepaid credits whose expiry ≤ month end |
| `services_complete` | contract, line | recognizes services revenue |
| `deliver_data` | contract, line | invoices and recognizes data license |
| `modify` | contract, line, new_amount, effective | upgrade/downgrade of a subscription line, prospective: unrecognized remainder + delta recognized ratably over the remaining term; for annual_in_advance, delta × remaining_days/term_days invoiced on effective date as invoice id `{contract}-{line}-MOD-{effective}` |
| `payment` | payment_id, customer, amount, remittance (array of invoice ids, may be empty), reason (optional) | bank line. Duplicate payment_id rejected (C-05). Applies to listed invoices oldest first; residual open amount on the listed invoices with a `reason` → DeductionsReceivable (reason code kept); without a reason the residual stays in AR. Excess or no remittance → stays in UnappliedCash. |
| `match` | payment_id, invoice | cash-app analyst applies unapplied cash to an invoice later |
| `dispute` | invoice, reason | opens a dispute (clock starts) |
| `resolve_dispute` | invoice, outcome ("credit" \| "collect"), amount | credit → credit memo against the deduction/AR, contra the original revenue stream; collect → moves deduction back to AR |
| `provision_allowance` | amount | Bad debt expense / allowance |
| `write_off` | invoice, amount, posted_by, approved_by | posted_by == approved_by → rejected, logged as SoD exception (C-09) |
| `sign` | contract | not needed: contracts are signed on their `signed` date automatically |

Credit check (C-01): at `signed`, if customer's open AR + contract total fixed value > credit_limit,
the contract stays Draft (credit hold) and all its events are skipped and logged. Optional event
`credit_approve` { contract, approved_by } releases it (re-checks with override).

### 3.4 Invoice ids (deterministic, so remittances can reference them)
- advance, one-time or first annual invoice: `{contract}-{line}-{YYYY-MM of invoice date}`
- monthly (advance or arrears): `{contract}-{line}-{YYYY-MM of the service period}`
- modification: `{contract}-{line}-MOD-{YYYY-MM-DD}`
- credit memo: `CM-{invoice}`
Due date = invoice date + terms net days (terms are always "net N"; no early-payment discounts in v1).

### 3.5 Expected checks (`expected[]`)
- `{ "check": "account_balance", "account": "<Account>", "as_of": "...", "value": "..." }` (natural sign: positive for normal balance)
- `{ "check": "invoice_total", "invoice": "<id>", "value": "..." }`
- `{ "check": "control_exceptions", "control": "C-05", "value": 1 }`
- `{ "check": "contract_status", "contract": "K1", "value": "credit_hold" | "active" }`

---------------------------------------------------------------------------------
## 4. Headline controls (compile-time) — each needs a trybuild compile-fail test

1. **Entries balance.** `BalancedEntry` fields are private; the only constructor validates
   debits == credits. (DONE in ledger.rs.) Compile-fail: constructing `BalancedEntry { .. }` outside the module.
2. **Credit check at confirm.** `Contract<Draft>` / `Contract<Active>` typestate. Only
   `Contract<Draft>::confirm(&CreditCheck) -> Result<Contract<Active>, CreditHold>` produces Active.
   Billing and provisioning functions take `&Contract<Active>`. Compile-fail: billing a `Contract<Draft>`.
3. **Can't bill outside the contract.** `Invoice` is only constructible from a `BillingSource`:
   `BillingSource::Scheduled(ScheduleLine)` or `BillingSource::Usage(ClosedUsagePeriod)`.
   `ClosedUsagePeriod` has private fields and is only returned by `UsagePeriod::close(self)`
   (which consumes the open period). Compile-fail: invoicing an open `UsagePeriod`.
4. **Apply a payment once.** `cash::apply(payment: Payment, ...)` takes `Payment` by value
   (no Clone/Copy). Compile-fail: calling apply twice with the same payment. Runtime
   complement: bank-feed dedupe on payment_id (C-05).

---------------------------------------------------------------------------------
## 5. SOX controls (controls/rcm.csv)

Columns: `control_id,process,risk,assertion,control,nature,frequency,type,test`
(nature = preventive|detective; type = automated|manual|compile-time).

| id | control |
|---|---|
| C-01 | Credit check before a contract goes active |
| C-02 | Invoices only from a billing schedule or closed usage period (compile-time) |
| C-03 | Every journal entry balances (compile-time + runtime) |
| C-04 | Usage events deduplicated by event_id |
| C-05 | Bank lines deduplicated by payment_id; a payment is applied once |
| C-06 | Usage rated with the contract's pricing; invoice = rated usage (recompute check) |
| C-07 | Cutoff: usage in a closed period is flagged and booked to the next open period |
| C-08 | Revenue roll-forwards tie: DeferredRevenue and UnbilledReceivable beginning + adds − releases = ending, and to GL |
| C-09 | Segregation of duties: write-off poster ≠ approver |
| C-10 | Report completeness & accuracy (IPE): every report's totals tie to the GL |
| C-11 | Ratable schedules sum exactly to contract value (no rounding drift) |
| C-12 | Trial balance: total debits = total credits at every period end |

Each control result row: `control_id, scenario, population, exceptions, result (Pass|Exception), evidence_file, note`.
"Exception" where the control correctly caught bad input is still an effective control —
record it as `Pass` with the exceptions counted and explained (e.g., "1 duplicate bank line rejected").
A control *fails* only if the engine let something bad through (that must make the test suite fail).

---------------------------------------------------------------------------------
## 6. Metrics (metrics.rs)

Stage clocks, per item, in days:
- provisioning lag: signed → provision
- billing lag: billing trigger (schedule date or period close) → invoice date (0 in v1 unless delayed; keep the field)
- days to pay: invoice date → payment received
- days to apply: payment received → applied (0 if applied on receipt; `match` events create lag)
- dispute cycle: dispute → resolve_dispute

Flow table (Little's Law) per stage over the run: average items in the stage (WIP),
items completed per day (throughput), implied cycle time = WIP ÷ throughput, measured
average cycle time. Plus DSO (count-back is fine, or simple: AR ÷ trailing 90-day billings × 90).

---------------------------------------------------------------------------------
## 7. CLI and evidence pack

```
ledgerline run [scenarios_dir] [--out evidence] [--as-of YYYY-MM-DD]
```
Default scenarios_dir = `scenarios`, out = `evidence`. `--as-of` replays only events up to that
date (time travel). Writes, per scenario in `evidence/<id>/` and combined in `evidence/`:
journal.csv, trial_balance.csv, rollforward_deferred_revenue.csv, rollforward_unbilled.csv,
rollforward_ar.csv, aging.csv, invoices.csv, clocks.csv, flow.csv, checks.csv (expected vs actual),
control_results.csv, and `EVIDENCE.md` (a one-page summary: scenarios run, checks passed, controls,
exceptions caught, trial balance tie-out). Exit code non-zero if any expected check or control fails.

Prints a short console summary table.

---------------------------------------------------------------------------------
## 8. AI and automation layer (designed in from v1)

Principle: **rules first, AI for the residue, controls on both.** Deterministic rules handle
everything they can (exact remittance matches, rating, schedules, postings). Generative AI is
used only where rules run out (messy remittances, dispute reason coding, collections drafting,
usage-anomaly explanations), and it only ever *proposes*: the engine's controls decide.
Controls follow the COSO 2013 components as applied to generative AI (control environment,
risk assessment, control activities, information & communication, monitoring).

### 8.1 The Suggester seam (src/ai.rs)
```rust
pub trait Suggester {
    fn suggest_match(&self, ctx: &MatchContext) -> Option<AiSuggestion>;
}
pub struct AiSuggestion {
    pub payment_id: String, pub invoice: String, pub amount: Money,
    pub confidence: Decimal,      // 0..1
    pub model: String,            // model id + version, logged
    pub prompt_version: String,   // logged; changes are change-managed
    pub rationale: String,
}
```
v1 ships `ReplaySuggester`, which returns suggestions recorded in the scenario file
(event `ai_suggestion`), so tests are deterministic and run offline with no API key.
A Claude-backed suggester is v2 (same trait; see the Cash Application Desk project).

### 8.2 Scenario event
| type | fields | effect |
|---|---|---|
| `ai_suggestion` | payment_id, invoice, amount, confidence, model, prompt_version, rationale | passes through the AI gate (below); auto-applied, or routed to the human review queue |
| `review` | payment_id, invoice, decision ("approve" \| "reject"), reviewer | human decision on a routed suggestion; approve → apply |

### 8.3 The AI gate (policy in controls/ai_policy.json, change-managed)
Auto-apply only if ALL hold: confidence ≥ `min_confidence` (0.90), amount ≤ `max_auto_amount`
("50000.00"), suggestion amount == open invoice amount (ties exactly), invoice belongs to the
paying customer, payment still has enough unapplied cash. Otherwise → review queue with the
failed reasons listed. Every suggestion, gate decision, reasons, reviewer and outcome is
written to `ai_log.csv` (model, prompt_version, confidence, rationale) — the audit trail.

### 8.4 AI controls (add to rcm.csv)
| id | control | COSO component |
|---|---|---|
| C-13 | AI suggestions auto-apply only inside policy thresholds; everything else gets human review | Control activities |
| C-14 | Every AI suggestion logged with model, prompt version, inputs ref, output, decision | Information & communication |
| C-15 | AI policy thresholds changed only with approval; policy file hash recorded in the evidence pack | Control environment / change mgmt |
| C-16 | AI accuracy monitored against ground truth (`expected` in scenarios: suggestion correct?) — precision of auto-applied matches must be 100%, false auto-applications = 0; reported per model/prompt version (drift) | Monitoring activities |
| C-17 | Reviewer ≠ the person who changed the AI policy (SoD) | Control activities |

### 8.5 Other automation hooks (v1 = deterministic, v2 = AI-assisted, same seams)
- Dispute reason coding (rules on keywords now; AI later) → reason codes on deductions.
- Collections: next-best-action per past-due invoice from aging + dispute state (rules now).
- Usage anomaly flag: period usage > 3× trailing average → flagged for review before invoicing.
- Close: every period close runs all controls automatically and writes the evidence pack.

---------------------------------------------------------------------------------
## 9. Terms & billing simulator (phase 2, after v1 is green)

The deal-desk question: *what do billing frequency and payment terms do to cash, and what
is that worth at our cost of capital?* Revenue under ASC 606 does not depend on billing or
payment terms, so the simulator replays the same contract under each variant and isolates
the cash and working-capital effect.

```
ledgerline compare <scenario.json> --variants variants/default.json --cost-of-capital 8.0
```

### 9.1 Variants file
```json
{
  "baseline": "annual-upfront-net30",
  "variants": [
    { "id": "annual-upfront-net30",   "billing": "annual_in_advance",     "terms": "net 30" },
    { "id": "multi-year-upfront",     "billing": "multi_year_upfront",    "terms": "net 30" },
    { "id": "semiannual-net30",       "billing": "semiannual_in_advance", "terms": "net 30" },
    { "id": "quarterly-net30",        "billing": "quarterly_in_advance",  "terms": "net 30" },
    { "id": "monthly-net15",          "billing": "monthly_in_advance",    "terms": "net 15" },
    { "id": "monthly-net60",          "billing": "monthly_in_advance",    "terms": "net 60" },
    { "id": "monthly-arrears-net30",  "billing": "monthly_in_arrears",    "terms": "net 30" },
    { "id": "custom",                 "billing": "quarterly_in_advance",  "terms": "net 45",
      "price_adjustment_pct": "-3.0", "days_late": 12 }
  ]
}
```
- billing: `multi_year_upfront` (whole term invoiced at start), `annual_in_advance`,
  `semiannual_in_advance`, `quarterly_in_advance`, `monthly_in_advance`, `monthly_in_arrears`.
- terms: `due on receipt` (= net 0) or `net N` for any N (15, 30, 45, 60, 90, or custom).
- optional `price_adjustment_pct` (e.g. -3.0 = a 3% price concession offered for that structure,
  which DOES change revenue: report it separately), optional `days_late` (average days paid
  after due date; default 0) so the comparison can reflect real customer behavior.
- Usage/commit lines keep their own billing (arrears); the variant applies to fixed-fee lines.

### 9.2 Output (compare.csv + COMPARE.md, one row per variant)
billing, terms, total billed, total revenue (must equal baseline unless price_adjustment_pct is set —
control C-18), cash collected by month, average AR, average deferred revenue, average unbilled,
DSO, weighted-average days to cash, and **financing value vs baseline** = Σ over cash flows of
amount × ((1 + r)^(days earlier than baseline ÷ 365) − 1), r = cost of capital
(positive = cash arrives earlier than baseline). With a price adjustment, also show the
break-even cost of capital at which the concession pays for the earlier cash.
COMPARE.md: a plain-English table and one sentence per variant ("Monthly net 60 delays
$X of cash by Y days on average; at 8% that costs $Z").

### 9.3 Control
| id | control |
|---|---|
| C-18 | Revenue is invariant to billing frequency and payment terms (excluding explicit price adjustments); any difference is an exception |

---------------------------------------------------------------------------------
## 10. Credit-tiered terms policy (phase 2, with section 9)

Weaker credit = upfront payment or shorter terms; stronger credit = customers push for (and
can get) extended terms. Policy lives in `controls/credit_policy.json` (change-managed like
the AI policy; its hash goes in the evidence pack):

```json
{
  "policy_version": "2026-12-01",
  "tiers": {
    "A": { "label": "Strong",     "max_net_days": 60, "allowed_billing": ["any"], "prepay_required": false, "annual_default_pct": "0.5" },
    "B": { "label": "Good",       "max_net_days": 45, "allowed_billing": ["any"], "prepay_required": false, "annual_default_pct": "1.5" },
    "C": { "label": "Watch",      "max_net_days": 15, "allowed_billing": ["annual_in_advance", "multi_year_upfront", "quarterly_in_advance"], "prepay_required": false, "annual_default_pct": "5.0" },
    "D": { "label": "High risk",  "max_net_days": 0,  "allowed_billing": ["annual_in_advance", "multi_year_upfront"], "prepay_required": true, "annual_default_pct": "15.0" }
  },
  "loss_given_default_pct": "60.0"
}
```
Default-rate figures are illustrative assumptions, labeled as such everywhere they appear.

- Scenario customers gain `"credit_rating": "A" | "B" | "C" | "D"` (default "B" if absent).
- At confirm (with the C-01 credit-limit check): the contract's billing and terms must fit the
  customer's tier. If not → `policy_exception`, contract stays Draft until a `credit_approve`
  event with an approver (approver ≠ the sales owner; `sales_owner` optional on contract).
- `prepay_required` (tier D): service can't be provisioned until the first invoice is paid —
  `provision` before payment is blocked and logged.

Controls:
| id | control |
|---|---|
| C-19 | Billing frequency and payment terms fit the customer's credit tier, or carry an approved exception |
| C-20 | Prepay-required customers are not provisioned before payment |

Simulator (section 9) additions: `compare --rating A|B|C|D`
- marks each variant **allowed / needs exception** for that tier;
- adds **expected credit loss** = average AR exposure × annual default % × loss-given-default ×
  (days in run ÷ 365), and **risk-adjusted value** = financing value − change in expected credit
  loss vs baseline. Plain-English line per variant, e.g. "Net 60 for a B customer: cash 30 days
  later than net 30 costs $X at 8%, plus $Y more expected credit loss."

New scenarios: S21 tier D customer must prepay (provision before payment blocked, then allowed);
S22 tier A customer gets net 60 within policy; S23 tier C customer asks for monthly net 45 →
policy exception, approved by a credit manager; S24 same request approved by the sales owner →
rejected (SoD).

---------------------------------------------------------------------------------
## 11. AI controls by capability (phase 2)

Source (verified 2026-12-12 from the publication itself): COSO, *Achieving Effective Internal
Control Over Generative AI (GenAI)* (2026; D. Wood, S. Emett, M. Eulerich, J. Guthrie, J. Pikoos).
Cite it as "COSO (2026)" with no month. Use its terms:
- Eight capability types: (1) data extraction and ingestion, (2) data transformation and
  integration, (3) automated transaction processing and reconciliation, (4) workflow
  orchestration and autonomous task execution, (5) judgment, forecasting, and insight
  generation, (6) AI-powered monitoring and continuous review, (7) knowledge retrieval and
  summarization, (8) human–AI collaboration.
- Five foundational characteristics: probabilistic, dynamic, scalable, low barrier to entry,
  GenAI can help govern GenAI.
- Assurance approaches: human-in-the-loop review, performance testing on test populations,
  multi-model validation (against independent models or deterministic benchmark algorithms),
  data analytics monitoring, third-party validation.
- Its reconciliation auto-posting example = our AI gate: post only above a validated confidence
  threshold with no policy exceptions; threshold changes need multi-party approval, logged
  evidence, post-change sampling, and monitoring.
- Roadmap step 2 (inventory) and step 4 (map each control to a COSO component AND a capability type).
Paraphrase; don't reproduce its text (copyrighted).

| O2C step | AI capability | ICFR risk | Ledgerline control |
|---|---|---|---|
| Contract & order review | extraction | non-standard terms missed (variable consideration, termination rights, multiple obligations) → ASC 606 errors | v2: confidence-gated extraction; low-confidence or non-standard clauses routed to revenue accounting with the source location |
| Billing | transformation | wrong price tier, duplicate invoices | deterministic checks between any AI output and posting: invoice = rated usage (C-06), no duplicate invoice ids (C-22) |
| Cash application | transaction processing | cash applied to the wrong customer/invoice | exception-based auto-apply gate (C-13): invoice, amount AND payer all match; short-pays to the AR queue |
| Credit & collections | judgment / insight | biased limits, unauthorized payment plans, bad reserve inputs | **advisory-only boundary (compile-time, C-23)**; human sign-off on credit changes |
| Disputes & deductions | retrieval + workflow | credit memos based on outdated policy or invented contract terms | AI-proposed credits must cite a contract line or policy id that exists (C-24); approval tiers by amount (C-21) |

### 11.1 New controls
| id | control |
|---|---|
| C-21 | Credit memos approved by amount tier: ≤ $1,000 one approver; ≤ $25,000 AR manager; above that, controller + a second approver; approver ≠ requester |
| C-22 | No duplicate invoice ids; re-billing requires a credit memo first |
| C-23 | AI is advisory-only for credit & collections: the type an AI component receives (`AdvisoryContext`) exposes read-only data and a `Draft` output; there is no method that changes a credit limit, rating, terms or payment plan. Compile-fail test proves it. |
| C-24 | AI-proposed credit memos must cite an existing contract line or policy id; unresolvable citations are rejected |
| C-25 | Separation: whoever works the review queue cannot change AI or credit policy files (policy `approved_by` ≠ any reviewer in the run) |

### 11.2 AI audit log (ai_log.csv columns)
timestamp, use_case_id, source_document_id, model, prompt_version, retrieved_context_ids,
confidence, output, gate_decision, failed_rules, reviewer, review_decision, ledger_entry_id.

### 11.3 AI use-case inventory (controls/ai_inventory.csv)
use_case_id, o2c_step, capability, description, materiality (high/medium/low ICFR risk), mode
(auto-with-gate / human-in-the-loop / advisory-only), owner_role, RACI (Revenue Accounting,
Billing/AR Ops, IT/Data, Internal Audit), controls, status (v1 / v2).
Rows: cash-app match suggestions (v1), dispute reason coding (v2), collections drafting (v2,
advisory-only, low), credit risk summary (v2, advisory-only), contract term extraction
(v2, high), usage-spike explanations (v2, low).

### 11.4 Monitoring (monitoring.csv, in the evidence pack)
Per model + prompt version: suggestions, auto-applied %, routed %, human override rate
(reviewer rejected or changed an AI proposal), exception rate, auto-apply precision vs ground
truth, credit memos reversed after close. Thresholds in ai_policy.json; breach → flagged in EVIDENCE.md.

### 11.5 Additions from COSO (2026)
- rcm.csv gains two columns: `coso_component` and `capability_type` (one of the eight, or "n/a — deterministic").
- ai_inventory.csv columns follow roadmap step 2: use_case_id, capability_type, owner_role, objective,
  data_sources, model, deployment, criticality, dependencies, version, change_log_ref, plus the
  RACI/mode/controls/status columns above.
- C-26 Threshold change discipline: any change to ai_policy.json requires two approvers in its
  change_log and triggers post-change sampling — the engine re-runs the AI scenarios and reports
  auto-apply precision before vs after in EVIDENCE.md.
- C-27 Deterministic benchmark: every AI-proposed match is re-checked by the rules engine
  (customer, invoice open, amount ties) — COSO's "multi-model validation against deterministic
  benchmark algorithms". v2 adds side-by-side validation of a new model/prompt version against
  the prior one on the same scenarios before it goes live.
- monitoring.csv adds precision and recall per model/prompt version and the confidence-score
  distribution (shifts can signal drift).

---------------------------------------------------------------------------------
## 12. Quote-to-cash extension: quote, deal desk, three-way match (phase 3)

Note: the field lists and close-blackout rule below are Ledgerline design choices drawn from
industry practice. Do NOT attribute them to COSO (2026), which states logging and change
control requirements only in general terms.

### 12.1 Quote (scenario: optional `quote` on each contract)
```json
"quote": { "quote_id": "Q-1001", "sales_owner": "rep-07",
  "lines": [ { "line": "L1", "list_price": "130000.00", "quoted_price": "120000.00", "ai_suggested": true } ],
  "clauses": ["standard"],            // or e.g. "sla_credits", "termination_for_convenience", "acceptance_clause", "mfn_pricing"
  "approvals": [ { "role": "deal_desk", "by": "dd-02" } ] }
```
- Price book: `controls/price_book.json` per line kind: max discount % without approval
  (e.g. 10%), floor % requiring finance approval (e.g. 25%), approver roles.
- C-28 Discount authority: discount ≤ 10% auto; >10% needs deal_desk; >25% needs finance;
  AI-suggested prices follow the same gates (no special path); approver ≠ sales_owner.
- C-29 Non-standard clauses: any clause other than "standard" requires a `revenue_accounting`
  approval before the contract can go active, and is recorded with its ASC 606 effect:
  acceptance_clause → revenue for affected lines waits for an `acceptance` event;
  termination_for_convenience → enforceable term may be shorter (flag only in v1);
  sla_credits → variable consideration (flag only in v1).

### 12.2 Three-way match (sixth compile-time control)
`order_form` on the contract = what the signed document says (`document_sha256`, lines with
quantities/prices, start, end, billing, terms). `reconcile(&Quote, &OrderForm, &Contract<Draft>)
-> Result<ThreeWayMatch, Vec<Mismatch>>`; `ThreeWayMatch` has private fields and is required by
`Contract<Draft>::confirm`. Compile-fail test: confirming without a ThreeWayMatch.
- C-30 Quote = signed order form = contract (prices, quantities, dates, billing frequency, terms)
  before activation; mismatches listed and the contract held.

### 12.3 Lineage and change discipline
- Every ledger entry and ai_log row carries lineage: quote_id, contract_id, invoice_id,
  source_document_sha256 (as provided in the scenario).
- ai_log adds: field_confidence (JSON), policy_flags, override_reason_code, approval_timestamp.
- C-31 Close blackout: policy files (ai_policy, credit_policy, price_book) may not change between
  a period's last day and its close_period event + 3 days; changes dated inside the window are
  rejected and logged.
- C-32 Sales roles (sales_owner) may not approve their own deals or change any policy file.

New scenarios: S25 discount within authority; S26 AI-suggested 30% discount → finance approval
required; S27 acceptance clause defers revenue until acceptance; S28 three-way mismatch
(order form billing quarterly vs contract annual) → held; S29 policy change during close blackout → rejected.

---------------------------------------------------------------------------------
## 13. Collections & close / reporting controls

Not attributed to COSO (industry practice; our design). Phase 2 = 13.1–13.3; phase 3 = 13.4.

### 13.1 Credit memo integrity (phase 2)
- C-33 Every credit memo references an existing invoice id; amount ≤ that invoice's billed amount
  less prior credits; it posts contra the invoice's own revenue stream; approval tier per C-21.
- Disputes above `dispute_materiality` (credit_policy.json, e.g. $10,000) route to an AR specialist role;
  valid short-pays (reason codes like `sla_breach`) are reserved, not left in collectible AR.

### 13.2 CECL allowance by rule (phase 2)
`controls/cecl_policy.json`: loss rate % per aging pool (Current, 1-30, 31-60, 61-90, 90+), optional
uplift per credit tier, `model_version`, `approved_by` (Controller role). At each close_period:
required allowance = Σ pool balance × rate; post the true-up (provision or release).
- C-34 Allowance = policy calculation (recompute check); model version locked during close blackout;
  back-test table in the evidence pack: prior-period reserve vs actual write-offs since.
AI may produce commentary on reserve drivers (advisory-only, §11), never the rates.

### 13.3 Disclosures computed, not written (phase 2)
Evidence pack adds: `rpo.csv` (remaining performance obligations per contract: contracted fixed
consideration not yet recognized, split ≤12 months / >12 months; usage excluded per the
variable-consideration practical expedient — note it), `revenue_disaggregation.csv` (by revenue
stream × month), both tied to the trial balance (C-10 IPE).

### 13.4 Grounded close commentary (phase 3)
Event `ai_commentary` { period, model, prompt_version, text, citations: [ { "figure": "41.2",
"query": "dso", "period": "2026-03" } ] }. The checker recomputes every cited figure from the
ledger for a CLOSED period, and scans the text for numbers with no citation.
- C-35 Every figure in AI close commentary traces to a ledger query on a closed period; any
  uncited or mismatched figure rejects the commentary (logged in ai_log).
- C-36 Outreach/dunning drafts use approved templates only and cannot alter due dates, terms or
  amounts (covered by the advisory-only type boundary, C-23).

### 13.5 Lineage chain, quote to close
quote_id → contract_id → invoice_id / payment_id → dispute_id / credit_memo_id → journal entry id
→ close report id. EVIDENCE.md includes one worked walkthrough tracing a single dollar end to end.

---------------------------------------------------------------------------------
## 14. Consumption cloud billing (phase 2b): plans, trials, marketplaces, self-serve

The seller in these scenarios runs a managed analytical database priced the way usage-based
cloud databases are commonly sold (published cloud database pricing is the reference for the
*structure*). The rate card below is fictional. Customers and data are synthetic.

### 14.1 Rate card (illustrative)
| metric | unit metered | Basic | Scale | Enterprise | pricing type |
|---|---|---|---|---|---|
| `compute_minutes` | compute-unit-minutes (1 unit = 8 GiB RAM, 2 vCPU) | 0.0040 | 0.0055 | 0.0070 | flat |
| `storage_gb` | GB stored, one reading per day (compressed data) | 0.024 / GB-month | same | same | `daily_average` |
| `backup_gb` | GB of backups, one reading per day | 0.024 / GB-month | same | same | `daily_average` |
| `egress_public_gb` | GB to the public internet | 0.10 | same | same | flat |
| `egress_region_gb` | GB cross-region | 0.03 | same | same | flat |

Idle services meter no compute (scale to zero); storage is billed every day it is kept.

New pricing type: `{ "type": "daily_average", "unit_price": "0.024" }` — amount =
(Σ daily readings in the segment ÷ days in the calendar month) × unit_price. Additive across
segments, so a month cut into pieces bills the same total as the whole month.

### 14.2 Segments: one mechanism for every mid-month cut
A usage period (calendar month) can be cut into **segments**. A cut closes the open segment
(it becomes a `ClosedUsagePeriod`, so C-02 is unchanged) and starts a new one. Cuts come from:
1. a plan change (`change_plan`) — usage dated before `effective` is rated at the old pricing;
2. trial credits expiring mid-month — usage on or before the expiry date can draw the credits;
3. a payment threshold being reached (§14.5) — the threshold invoice;
4. a switch from marketplace to card billing (§14.4).
Month-end `close_period` closes the last segment. Each segment of each usage line is rated on
its own (judgment: tiered and peak-day pricing are rated per segment, not per month; flat and
daily-average are additive, so the split never changes the total). Invoice ids for segments
before the last: `{contract}-{line}-{YYYY-MM}-S{n}`; the month-end segment keeps the v1 id.

Event: `change_plan` { contract, line, effective, plan, pricing } — prospective only; usage dated
before `effective` that arrives later is rated in the open segment and noted (cutoff note).

### 14.3 Trial credits (`promo_credits` line)
`{ "kind": "promo_credits", "amount": "300.00", "expires": "YYYY-MM-DD" }`
- Never invoiced (no schedule line). Funds a credit pool on the contract start date.
- Usage covered by trial credits is not billed and earns **no revenue**: nothing was promised for
  consideration (judgment, documented). Uncovered usage bills normally at the plan price.
- The pool ends on `expires` or when used up, whichever is first. Unused trial credits expire with
  **no breakage** (no cash was received, so there is no contract liability to release).
- Draw order when a contract has several pools: earliest expiry first; ties go trial before paid.
  All credits (trial and committed) are used before anything is billed to a marketplace or card.
- Memo ledger (not GL): `promo_ledger.csv` with funded, drawn (at list price), expired.

### 14.4 Payers: direct, card, marketplace
Customer fields (all optional, defaults = v1 behaviour):
- `payment_method`: `"invoice"` (v1, net N) | `"card"` | `"marketplace"`.
- `marketplace`: `{ "name": "AWS", "fee_pct": "3.0", "disbursement_day": 5 }` when payment_method is marketplace.
- `backup_card`: true/false (a marketplace org may keep a card that is charged only if the
  marketplace cannot be billed).
- `spend_alert`: amount per billing period (§14.6).

**Card (self-serve PAYG).** Invoices are due on receipt and auto-charged on the invoice date.
Event `charge_failed` { invoice, date } stops the auto-charge for that invoice and opens dunning:
14-day grace (suspension on day 15 if still uncollected), then the organization is suspended:
further usage is refused and logged; a later successful retry reinstates it.
Event `charge_retry` { invoice, date } collects it. Cash from a successful charge posts like a
payment with the invoice as remittance (card processing fees are out of scope; noted as a limit).

**Marketplace.** The marketplace bills the end customer and pays the seller; the seller's
receivable is from the marketplace. Judgments:
- The seller is the **principal** (it controls the service and sets the price; the marketplace is
  an agent collecting on its behalf), so revenue is recorded **gross** and the marketplace fee is
  a selling cost, accrued when the invoice is issued: Dr MarketplaceFees / Cr AccruedMarketplaceFees.
- AR stays gross until disbursement, so aging and DSO still mean something.
- Credit check: collection risk sits with the marketplace, so the end customer's credit limit is
  not applied (decision logged as "marketplace-billed").
- Invoices for calendar-month usage are issued on the month-end close; the marketplace disburses
  on `disbursement_day` of the following month.
Event `marketplace_disbursement` { payment_id, marketplace, amount, invoices: [..] } — posts
Dr Cash (net) + Dr AccruedMarketplaceFees / Cr AccountsReceivable (gross). A difference between
net cash and gross − fee stays in AR and is flagged (C-38).
Event `change_payment_method` { customer, to, effective }:
- marketplace → card: cut a segment (§14.2); usage before the switch goes to the marketplace,
  the rest to the card at month end.
- card → marketplace: no cut; all uninvoiced usage of the period goes to the marketplace.
Consumption order: credits (trial and committed, in the §14.3 draw order) → marketplace PAYG or card.
If marketplace billing fails and the org has `backup_card`, the backup card is charged and the
accrued marketplace fee reversed; without one, the failure enters card dunning.

### 14.5 Payment thresholds (pay-as-you-go card)
Marketplace customers are invoiced monthly, so thresholds apply to card customers only.
When a card customer's period-to-date billable amount (after credits) reaches the threshold,
the engine cuts a segment and issues a threshold invoice for usage to date, due on receipt.
Thresholds: 1,000.00 → 5,000.00 after the first successful threshold payment → 10,000.00 after
the second. Several invoices in one month are normal; all are due on receipt.

### 14.6 Spend alerts (notifications only)
If `spend_alert` is set, the engine records a notification when gross period-to-date usage
crosses 50%, 75%, 90% and 100% of it (each at most once per period). Alerts never cap usage.
Trial and committed credit pools notify at 50%, 75% and 90% consumed. Output: `alerts.csv`.
The customer can change the amount themselves with a `set_spend_alert` event (`amount` 0 turns
alerts off); the new line takes effect that day and its levels start fresh for the current month.

### 14.7 Controls (add to rcm.csv)
- C-37 Threshold invoicing completeness: no PAYG customer ends a day with period-to-date
  uninvoiced billable usage at or above its threshold (recompute check).
- C-38 Marketplace disbursement reconciliation: net cash = gross invoices − fee for each
  disbursement; differences listed and left in AR.
- C-39 Trial credits: never invoiced, no revenue posted for covered usage, no breakage at
  expiry (recompute from the promo ledger).
- C-40 Card dunning: every failed charge has a retry or a suspension within the 14-day grace.
- C-41 Plan changes are prospective: every rated segment uses the pricing in effect for its
  dates (recompute check, extends C-06 to segments).

### 14.8 Scenarios
- S21 Trial to pay-as-you-go: $300 trial credits, expiry mid-month, card added, overage billed.
- S22 Plan upgrade mid-month (Basic → Scale): two segments, two rates, storage daily average.
- S23 Payment thresholds: card PAYG crosses 1,000 then 5,000 in one month; threshold invoices.
- S24 Failed card charge: dunning, 14-day grace, retry collects (and a second org is suspended).
- S25 AWS Marketplace committed contract: prepaid credits drawn first, then marketplace PAYG
  overage; disbursement net of fee; one short disbursement flagged by C-38.
- S26 Switch from marketplace to card mid-month: usage split between payers.
- S27 Spend alerts: 50/75/90/100% notifications, and committed credits 50/75/90%.

### 14.9 Built (phase 2b)
Implemented in `usage.rs` (daily-average rating, segments), `engine.rs` (cuts, trial pools, card
charging and dunning, thresholds, marketplace fees and disbursements, plan and payer changes,
alerts), `controls.rs` (C-37..C-41) and `report.rs` (`promo_ledger.csv`, `alerts.csv`,
`billing_events.csv`, `payg.csv`, `credit_pools.csv` with credit left after this month's usage
so far, a `payer` column on `invoices.csv`). The console adds a customer billing page
(`#/portal/<id>`): month-to-date usage against the customer's spend alert, plan and plan change,
card threshold or marketplace, credits left, alerts sent, invoices and charges. Scenarios S21–S27 add 64 checks
(167/167 overall). Out of scope, noted: card processing fees, partial card captures, refunds of
card charges, marketplace private-offer negotiation, and currency other than USD.

---------------------------------------------------------------------------------
## 15. Metering: from the product to the invoice (phase 2c)

Usage revenue leaks before billing sees it, and nobody complains about a bill that is too low.
This stage sits in front of billing. `usage` events (already totalled by contract) and raw
`meter_read` events (by product service) go through the same intake.

### 15.1 Inputs
- Scenario fields: `meters` { meter, metric, unit, daily } and `services` { service, contract }.
- `meter_read` { event_id, service, meter, quantity, used_on? } where the event date is when it arrived.
- `source_total` { service, meter, used_on, quantity } is the product's own count, kept separately
  from the readings it sends. Without an independent total, completeness can't be tested.
- `register_service`, `map_meter`: fix the reason a reading is held; held readings are released.
- `metering_rejected`, `metering_accepted` { contract, metric, used_on }: marketplace replies.

### 15.2 One place for every reading
received = duplicate + refused + held + invoiced + waiting for month end, by meter
(`meter_flow.csv`; `meter_readings.csv` traces each reading to its invoice).

Judgments:
- **Hold, don't drop or guess.** No contract, no price, or a date outside the term: the reading is
  held with the reason. Released usage keeps its own date, so if that month has closed it goes
  through the normal cutoff rule (C-07).
- **Silence means different things.** Compute scales to zero, so no compute reading is normal.
  Storage is billed every day it is kept, so a missing day is a fault. Only `daily` meters are
  checked, with one day allowed for late arrival.
- **A rejected marketplace record is unpaid usage.** The invoice stands; the record stays open with
  its value until the marketplace accepts it.
- Missing usage is never estimated onto an invoice. The gap is valued and worked instead.

### 15.3 Controls and scenario
C-42 completeness, C-43 unbillable usage held, C-44 quiet meters, C-45 marketplace records.
S28 runs all four with the arithmetic shown. Limits: corrections that lower usage already invoiced go through a dispute credit,
and prepaid credit usage is also sent to the marketplace.

---------------------------------------------------------------------------------
## 16. Meter registry and launch readiness (phase 2d)

A **capability** is anything new to bill, such as an AI query assistant. It can't bill until it has
passed a launch kit: requested, priced, tested, signed off, live. Until then its usage is held.

### 16.1 Inputs
- `register_capability` { capability, meter, metric, billing_unit, source_unit?, daily?, owner }.
- `set_capability_rating` { capability, price_ref or credits_per_unit, conversion, cost_per_unit? }.
  One credit is 1.00. `price_ref` names a line in the scenario's `rate_card`. `conversion` is
  { factor, rounding: up / nearest / down, granularity: per_reading / per_day / per_period }, and the
  factor may be a fraction ("1/60"), so it stays exact.
- `add_billing_test` { test_id, capability, readings, expected { quantity_billed, amount } }.
- `revenue_signoff` { capability, by, note } and `go_live` { capability }.
- Meters in the scenario's `meters` list are live from the start.

### 16.2 Rules and judgments
- **Tests run the code that bills.** There is no second copy of the math. Quantity and amount must
  both match exactly.
- **Go-live needs a price, at least one test, every test passing, and a sign-off.** There is no
  waiver: a launch without a test is the problem this section exists to stop. A refusal is logged
  with every reason.
- **A new rating clears the sign-off.** Revenue reviewed the old one. Once live, a new rating is
  refused: a price change is a plan change on each contract (C-41).
- **The contract's price bills.** The list price is what the tests run on.
- **Readings stay in source units** until they are rated. `per_period` rounds once per invoice, so a
  month cut in two rounds twice. The residual (billed less exact) is reported on every invoice and
  may not pass one billing unit.
- **Held usage keeps its own dates.** If its month has closed, it follows the cutoff rule (C-07).
- A deliberate launch hold is logged under C-46, not C-43, and doesn't count as missing usage.
- Red: no rating, no test or a failing test. Yellow: waiting for sign-off or go-live. Green: live.
- Time to monetize is the days from the request to the first invoice. Cost to serve is illustrative.

### 16.3 Compile-time control
`Capability<Requested>` becomes `Capability<Priced>` becomes `Capability<Live>`. Only `Live` has the
`rate` method that billing uses (`tests/compile_fail/bill_unlaunched_capability.rs`).

### 16.4 Outputs, controls and scenario
`capabilities.csv`, `billing_tests.csv`, `conversion_residuals.csv`, `capability_margin.csv`.
C-46 launch readiness, C-47 conversion and rounding. S29 takes one feature from request to first
invoice, including a refused go-live, with the arithmetic shown.

---------------------------------------------------------------------------------
## 17. Pre-bill review (phase 2d)

C-42 to C-45 catch usage that never arrives. This stage catches an invoice that is built wrong,
before the customer does. It is on when a scenario sets `"prebill_review": true`.

### 17.1 Drafts
At month close each usage invoice is a draft. Checks run. Clean drafts are issued; flagged ones wait.

**Accounting.** The month's usage revenue is accrued at close either way, and credits are drawn. A
release moves unbilled to AR, dated the release, and the terms run from that date. A correction or
void posts only the net difference, on the correction date: the closed month is not reopened, because
this is a change in estimate. If credits expired in between, the rebuilt invoice can still use them
(the usage came first) and what is left becomes breakage.

### 17.2 Checks
Thresholds are in `controls/prebill_policy.json`, change-managed like the AI policy.

| Check | Rule | |
|---|---|---|
| Rate | price differs from the signed contract plus its plan changes | hard stop |
| Duplicate | contract, line and period already invoiced or drafted | hard stop |
| Usage spike | over 3x the average of the last 3 periods (needs 2) | review |
| Out of band | charges more than 50% from last period | review |
| Went quiet | no usage after a period with some | review |
| Incomplete usage | an open C-42 gap or C-43 hold for this contract and month | review |
| Credit balance | charges are more than the prepaid credits left | review |

Judgments:
- **A hard stop can't be released, only corrected or voided.**
- **The rate check reads the contract, not the billing setup.** `load_price` is someone typing a price
  into the setup with no amendment. Without it the check would have nothing to disagree with.
- Spike and band compare a line's charges before credits, so a customer running through credits
  doesn't look like a drop. Months before a line was first used are not history: a launch isn't a spike.
- Comparisons need whole months, so an invoice cut mid-month gets only the two hard-stop checks.
- Thresholds are the same for every contract size. Scaling them would hide small, wrong invoices.
- Releasing an incomplete draft bills what is known; the rest follows when it arrives. A correction
  pulls late readings for that month into the rebuilt invoice.

### 17.3 Resolution
- `release_draft` { invoice, by, reason }, `void_draft` { invoice, by, reason }.
- `correct_draft` { invoice, by, root_cause, reason } rebuilds and rechecks after a fix. If the cause
  wasn't fixed, the draft stays held.
- `top_up_credits` { contract, line, amount, expires }: the fix when a signed top-up was never entered.
- `resolve_dispute` takes `root_cause` (billing_error, goodwill, dispute_other) and `missed_check`.

### 17.4 Compile-time control
Receivables accept only a `ReviewedInvoice`. A `DraftInvoice` becomes one by passing every check or by
a person's release (`tests/compile_fail/post_draft_invoice.rs`).

### 17.5 Billing quality
`billing_quality.csv`, one row per closed month, counted by the month billed for, so a late credit
marks down the bill run that caused it: right the first time, billing accuracy, metering reliability
(readings that reached their own month's bill run, duplicates and refused readings excluded), drafts
flagged, days held and time to monetize.

### 17.6 Outputs, controls and scenario
`prebill_review.csv`, `billing_quality.csv`. C-48 pre-bill review, C-49 billing accuracy monitoring.
With review off, C-48 still tests every issued price. S30 is a six-contract bill run with a release,
three corrections and a refused release, with the arithmetic shown.
