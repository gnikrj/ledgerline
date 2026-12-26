# Ledgerline

[![CI](https://github.com/gnikrj/ledgerline/actions/workflows/ci.yml/badge.svg)](https://github.com/gnikrj/ledgerline/actions/workflows/ci.yml)

Order-to-cash with the controls built in: a Rust engine for SaaS and DaaS companies where the key accounting controls are enforced by the compiler and every run produces SOX-style audit evidence.

**Proof:** 30 scenarios · 221/221 matched to the cent · 30 controls per run

## Quick start

Requires Rust (stable).

```
cargo test                                   # unit, scenario and compile-fail tests
cargo run --release -- run scenarios --out evidence
cargo run --release -- run scenarios --out evidence --as-of 2026-02-15   # replay to a past date
```

Scenarios are JSON files in `scenarios/` (format in `DESIGN.md` section 3). Each one carries its expected results with the arithmetic shown, so any number can be checked by hand. The browser build is `playground/build.sh`; `node playground/test_console.mjs` smoke-tests the console, and `node playground/test_breaks.mjs` runs every "Try to break it" button against every scenario it applies to and checks the promised control catches it.

## Usage

Ledgerline replays a company's contracts, usage, invoices and payments as one append-only event log. From that log it bills, recognizes revenue under ASC 606, applies cash, ages receivables, and tests its own controls. One command runs 30 scenarios end to end and writes an evidence pack that an auditor or controller could walk through.

> **Disclaimer.** All data is synthetic, and the accounting policies are illustrative. This is a portfolio project, not accounting advice or production software.

## See it

- **Console:** https://jeffreyrking.com/ledgerline/app/ is a demo company, Northbeam Data, run on the real engine compiled to WebAssembly. It has screens for metering, the bill run, launch readiness, AR, cash application, collections, revenue, analytics, close and controls, and today is always the real date. Every action appends an event and replays the engine. Nothing leaves the browser.
- **Try to break it:** https://jeffreyrking.com/ledgerline/#try lets you send a bank line twice, book usage into a closed month or let one person approve their own write-off, then watch which control catches it while the books still balance.

A demo script is in `DEMO.md`.

```
$ ledgerline run scenarios --out evidence

Ledgerline: 30 scenario(s), each scenario through its own as-of date

ID    Scenario                                                  Checks  Controls  TB tie Result
S01   Annual prepaid subscription starting mid-month               6/6     30/30     yes   PASS
S05   Prepaid credits drawn down by usage, with the unused ...     4/4     30/30     yes   PASS
S06   Mid-term upgrade of an annual subscription (prospecti...     5/5     30/30     yes   PASS
S10   Duplicate bank line (same payment_id twice)                  4/4     30/30     yes   PASS
S15   Subscription plus implementation services bundle with...     4/4     30/30     yes   PASS
S19   AI suggestions that fail the gate go to human review         4/4     30/30     yes   PASS
S22   Plan upgrade mid-month: Basic to Scale, then a back-d...   12/12     30/30     yes   PASS
S25   AWS Marketplace commit: credits first, then overage, ...   12/12     30/30     yes   PASS
...
Checks passed: 221/221. Potential defects caught by controls: 32. Scenarios failed: 0.
Overall: PASS
```

## Why this exists

Most order-to-cash problems don't live inside one system. They live in the hand-offs: usage that never got billed, an invoice that went out late, cash that arrived but was never applied, a credit that was granted without anyone checking the contract. End-to-end billing and revenue platforms such as Zuora handle this at scale. Ledgerline is a small, transparent reference model of the same path. It doesn't compete with those platforms; it shows the controls and the measurements that make the path trustworthy, in code you can read and tests you can run.

Three ideas run through it:

1. **Controls as code.** The most important controls can't be bypassed, because code that tries won't compile.
2. **Measure the whole clock, not just DSO.** Every hand-off is time-stamped, so the engine can show where days are lost, not just that they were.
3. **One event log feeds everything.** Billing, revenue, AR and every report come from the same entries, so they tie by construction. Any past date can be replayed (`--as-of`).

## Why Rust: controls the compiler enforces

Each of these is proven by a test in `tests/compile_fail/` that tries to break the rule and must fail to compile, for the right reason.

**1. Every journal entry balances (C-03).** `BalancedEntry` has private fields. The only way to make one is a constructor that rejects unequal debits and credits.
```rust
let entry = BalancedEntry::new(date, "Invoice K1-L1-2026-01", source, lines)?; // Err(Unbalanced) if debits != credits
// BalancedEntry { lines, .. }  →  error[E0451]: fields ... are private
```

**2. No billing before the credit check (C-01).** A contract starts as `Contract<Draft>`. Only `confirm` turns it into `Contract<Active>`, and billing accepts nothing else.
```rust
pub fn confirm(self, check: &CreditCheck) -> Result<Contract<Active>, CreditHold>
// schedule(&draft)  →  error[E0308]: expected `&Contract<Active>`, found `&Contract<Draft>`
```

**3. Can't bill outside the contract (C-02).** An invoice can only be issued from a `BillingSource`: a billing-schedule line or a *closed* usage period. Closing consumes the open period.
```rust
pub fn close(self) -> ClosedUsagePeriod
// BillingSource::Usage(open_period)  →  error[E0308]: expected `ClosedUsagePeriod`, found `UsagePeriod`
```

**4. A payment is applied once (C-05).** `apply` takes the `Payment` by value, and `Payment` can't be copied, so the same payment can't be applied twice. Duplicate bank lines are also rejected at runtime.
```rust
pub fn apply(payment: Payment, ar: &mut Receivables) -> Applied
// apply(payment, ..); apply(payment, ..)  →  error[E0382]: use of moved value: `payment`
```

**5. A new feature can't bill before launch (C-46).** Only `Capability<Live>` has the method that rates usage, and the only way to get one is a go-live that checks the price, the tests and the sign-off.
```rust
pub fn go_live(self, on: NaiveDate) -> Result<Capability<Live>, Refused>
// priced.rate(usage, ..)  →  error[E0599]: no method named `rate` found for `&Capability<Priced>`
```

**6. A draft can't reach receivables (C-48).** Receivables accept only a `ReviewedInvoice`: a draft that passed every check, or one a person released with a reason.
```rust
pub fn add(&mut self, reviewed: ReviewedInvoice)
// ar.add(draft)  →  error[E0308]: expected `ReviewedInvoice`, found `DraftInvoice`
```

Money is exact decimal (`rust_decimal`), never floating point. Ratable revenue is computed as a rounded cumulative amount, so a schedule always sums to the contract value to the cent (C-11).

## What it models

**Contract types (SaaS and DaaS):**

| Line | Billing | Revenue (ASC 606) |
|---|---|---|
| Subscription | annual or monthly, in advance | daily over the term |
| Usage | monthly in arrears; flat, tiered, peak-day or daily-average pricing | as used |
| Minimum commit | monthly in arrears, greater of minimum and usage | greater of minimum and usage |
| Prepaid credits | upfront | drawn down by usage; unused credits recognized as breakage at expiry |
| Trial credits | never invoiced | none: covered usage earns no revenue and unused credits lapse with no breakage |
| Implementation services | upfront | when complete |
| Data license | on delivery | at delivery (point in time) |
| Data access feed | annual in advance | daily over the term |

**Consumption cloud billing** (`DESIGN.md` section 14) follows the way usage-based cloud databases are sold, with a fictional rate card: compute by the unit-minute on Basic, Scale or Enterprise plans, storage billed on the daily average, plan changes mid-month, free trial credits, self-serve card customers with payment thresholds (1,000, then 5,000, then 10,000) and dunning, cloud marketplace billing (AWS, Google Cloud) with the fee accrued and payouts reconciled net, payer switches mid-month, and spend alerts. A mid-month change cuts the month into segments, each rated and invoiced on its own. The console shows both sides: a Usage billing screen and notifications for the finance team, and a billing page for each self-serve customer where they can watch their month, change plan, set their own spend alert, and retry a failed charge.

**Launching and billing** (`DESIGN.md` sections 16 and 17): a launch kit for new billable features, with tests that run through the same code that bills, unit conversion and rounding, and usage held until go-live. At month end usage invoices start as drafts. Seven checks look for a wrong price, a duplicate, a spike, missing usage and more; anything flagged waits for a person. Billing accuracy, right-first-time and time to first invoice are measured every month.

Also: reallocation of bundle prices by standalone selling price, prospective contract modifications (upgrades), usage cutoff, short-pays to deductions with reason codes, unapplied cash, disputes and credit memos, write-offs, and payment terms of "net N".

**Postings** follow a small chart of accounts: AR, unbilled receivable (contract asset), deductions, allowance, deferred revenue (contract liability), unapplied cash, five revenue streams, breakage, bad debt, and marketplace fees (expense and accrual). See `DESIGN.md` section 2.

## Controls

The risk-and-control matrix is `controls/rcm.csv`. Every run tests all 30 controls and records the result.

| ID | Control | Type |
|---|---|---|
| C-01 | Credit check before a contract goes active | compile-time + automated |
| C-02 | Invoices only from a billing schedule or closed usage period | compile-time |
| C-03 | Every journal entry balances | compile-time + automated |
| C-04 | Usage events deduplicated | automated |
| C-05 | Bank lines deduplicated; a payment is applied once | compile-time + automated |
| C-06 | Usage rating recomputed | automated |
| C-07 | Usage cutoff: late usage flagged and moved to the next open period | automated |
| C-08 | Deferred revenue, unbilled and AR roll-forwards tie to the GL | automated |
| C-09 | Write-off poster ≠ approver | automated |
| C-10 | Every report ties to the GL (IPE completeness and accuracy) | automated |
| C-11 | Ratable schedules sum exactly to contract value | automated |
| C-12 | Trial balance ties at every period end | automated |
| C-13 | AI suggestions auto-apply only inside policy thresholds | automated |
| C-14 | Every AI suggestion logged with model, prompt version and decision | automated |
| C-15 | AI policy changes are approved; policy hash recorded | IT-dependent manual |
| C-16 | AI accuracy monitored against known answers | IT-dependent manual |
| C-17 | A reviewer can't be the person who changed the AI policy | automated |
| C-37 | Card customers are invoiced when usage reaches the payment threshold | automated |
| C-38 | Marketplace payouts reconcile to invoices less fees; differences listed | automated |
| C-39 | Trial credits are never invoiced and earn no revenue or breakage | automated |
| C-40 | A failed card charge is collected or the account suspended within 14 days | automated |
| C-41 | Plan changes apply going forward; each invoice uses the plan in force for its dates | automated |
| C-42 | Every reading the product sends ends in one place, and billing agrees with the product's own daily total | automated |
| C-43 | Usage with no contract or no price is held, never billed and never dropped | automated |
| C-44 | A daily meter that stops reporting is flagged until it is backfilled | automated |
| C-45 | Usage records a cloud marketplace rejects stay open until accepted | automated |
| C-46 | A new feature can't bill until it is priced, tested and signed off; its usage is held | compile-time + automated |
| C-47 | Unit conversion and rounding recomputed; the difference stays within one unit an invoice | automated |
| C-48 | Every usage invoice is checked before it goes out; a wrong price can't be released | compile-time + automated |
| C-49 | Credits for billing errors tracked by cause; accuracy recomputed every month | automated |

A control that correctly catches a potential defect (a duplicate bank line, a same-person write-off) counts as a pass, and the exception is listed in the evidence pack. A control *fails* only if something bad got through, which fails the test suite.

## AI: rules first, AI for what's left, controls on both

Deterministic rules handle everything they can: exact remittance matches, pricing, schedules and postings. AI is used only where rules run out, such as matching a payment with a messy remittance, and it only ever proposes.

A suggestion is applied automatically only if confidence is at least 90%, the amount is $50,000 or less, the amount ties exactly to an open invoice, and the payer is the invoice's customer (`controls/ai_policy.json`). Everything else goes to a person. Every suggestion is logged with its model, prompt version, confidence, rationale, decision and reviewer (`ai_log.csv`), and the policy file's SHA-256 hash is recorded in each run.

v1 tests this offline with recorded suggestions, so it runs without an API key. A live model plugs into the same `Suggester` trait. The approach is aligned with the five COSO internal control components as applied to generative AI in COSO (2026), *Achieving Effective Internal Control Over Generative AI (GenAI)*.

## Measuring flow, not just DSO

DSO only sees time after an invoice exists. Ledgerline times every hand-off (`clocks.csv`) and applies Little's Law per stage (`flow.csv`), so a queue building at one stage shows up before it reaches DSO.

## The evidence pack

`ledgerline run` writes `evidence/EVIDENCE.md`, a one-page summary of scenarios, checks, controls, the exceptions caught, trial balance tie-outs, AI activity, and a worked example that traces one invoice from contract to trial balance using the real journal entry numbers. Alongside it, per scenario and combined: journal, trial balance, roll-forwards, aging, invoices, obligations, payments, contracts, clocks, flow, checks, control results, exceptions and the AI log, all as CSV.

## Accounting judgments and known limits

Where the spec left a choice open, the treatment and the reason are listed in `docs/JUDGMENTS.md`. Known simplifications in v1:

- Contract assets and liabilities are kept gross by account, not netted per contract for presentation.
- A credit memo is charged entirely against the invoice's revenue stream, even if part of that invoice is still deferred. A fuller treatment would split it between deferred and recognized revenue.
- The allowance is not modeled as an expected-loss (CECL) calculation yet; write-offs can take it below zero if nothing was provisioned first.
- Pre-bill review covers usage invoices. Subscription and other scheduled invoices go straight out.
- The review thresholds are the same for every contract, and cost to serve is illustrative.
- Correcting an invoice that has already been sent goes through a dispute credit, not a rebill.
- USD only, a command-line tool, and no persistence beyond the scenario files and evidence output.

## What's next

Specified in `DESIGN.md` and planned as follow-up releases:

- **Terms and billing simulator:** the same contract billed upfront, annually, quarterly, monthly or in arrears, on net 0 to 90 or custom terms, with the cash effect valued at a cost of capital. Revenue must not change (a new control).
- **Credit-tiered terms:** a customer's credit rating sets the terms it can get; exceptions need an approver who isn't the seller.
- **AI controls by capability:** an advisory-only boundary for credit and collections enforced by the compiler, citation checks for AI-proposed credits, an AI use-case inventory and drift monitoring.
- **Quote-to-cash:** discount authority, non-standard clause routing, and a three-way match between quote, signed order form and contract, also enforced by the compiler.
- **Close:** CECL allowance by rule, remaining performance obligation disclosures, and AI close commentary in which every number must trace to the ledger.

## Repository map

```
src/        money, ledger, scenario, contract, usage, billing, revenue, cash,
            collections, metering, capability, prebill, quality, ai, metrics,
            controls, engine, report, main
tests/      compile_fail/ (the compiler-enforced controls), scenarios.rs
scenarios/  S01–S30 scenario files
controls/   rcm.csv, ai_policy.json, prebill_policy.json
docs/       landing page + playground (GitHub Pages), JUDGMENTS.md, SCENARIO_FIXES.md
playground/ the engine compiled to WebAssembly for the browser
DESIGN.md   the full specification
```

Built with AI pair-programming (Claude Code). The accounting design, scenarios and judgments were reviewed by hand.
