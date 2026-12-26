# S12 - Credit hold: contract exceeds credit limit, second customer passes

Result: **PASS**. Replayed through 2026-01-31.

Lakeshore Staffing has a credit limit of 20000.00 and signs K1 for an annual 25000.00. Open AR 0.00 + contract 25000.00 = 25000.00 > 20000.00, so K1 stays in credit_hold (C-01). Its provision event is skipped and logged, and nothing is invoiced. Maple Terrace Clinics (limit 100000.00) signs K2 for 18000.00: 0.00 + 18000.00 is under the limit, so K2 becomes active and K2-L1-2026-01 = 18000.00 is invoiced on its start date. AR at 2026-01-31 = 18000.00 (K2 only). Why it matters: a contract over the customer's credit limit must not generate billing or revenue until credit is approved. The check runs automatically at signature.

## Expected checks (4 of 4 passed)

| Check | Expected | Actual | Status |
|---|---|---|---|
| contract K1 status | credit_hold | credit_hold | Pass |
| contract K2 status | active | active | Pass |
| invoice K2-L1-2026-01 total | 18000.00 | 18000.00 | Pass |
| AccountsReceivable at 2026-01-31 | 18000.00 | 18000.00 | Pass |

## Controls

| Control | Population | Exceptions caught | Result | Note |
|---|---|---|---|---|
| C-01 Credit check before activation | 2 | 1 | Pass | 1 contract(s) held for credit; events skipped and logged until a credit_approve |
| C-02 Invoices only from schedule or closed usage | 1 | 0 | Pass | every invoice traces to a schedule line or a closed usage period (also enforced by the compiler) |
| C-03 Every journal entry balances | 2 | 0 | Pass | debits equal credits on every posted entry |
| C-04 Usage deduplicated by event_id | 0 | 0 | Pass | no duplicate event_ids |
| C-05 Bank lines deduplicated; payment applied once | 0 | 0 | Pass | no duplicate bank lines |
| C-06 Usage rating recomputed | 0 | 0 | Pass | each usage and commit invoice recomputed from contract pricing |
| C-07 Usage cutoff | 0 | 0 | Pass | no usage arrived after its period closed |
| C-08 Roll-forwards tie to the GL | 3 | 0 | Pass | beginning + additions - releases = ending, and ending = GL, for DeferredRevenue, UnbilledReceivable and AR |
| C-09 Write-off segregation of duties | 0 | 0 | Pass | 0 same-person write-off(s) rejected; 0 valid write-off(s) posted |
| C-10 Report completeness and accuracy (IPE) | 4 | 0 | Pass | aging, deductions, unapplied cash and invoice register each agree to the GL |
| C-11 Ratable schedules sum to contract value | 1 | 0 | Pass | cumulative method: schedules never exceed, and finish exactly at, the allocated price |
| C-12 Trial balance ties at period end | 1 | 0 | Pass | total debits equal total credits at every period end |
| C-13 AI auto-apply gate | 0 | 0 | Pass | 0 suggestion(s) routed to human review; only in-policy suggestions auto-applied |
| C-14 AI audit trail | 0 | 0 | Pass | every suggestion logged with model, prompt version, confidence, rationale, gate result and outcome |
| C-15 AI policy change management | 1 | 0 | Pass | policy 2026-12-01 (controls/ai_policy.json); SHA-256 a76189ddb50e5a89fc3b0124ec4e44d428dd5f291f04b207caec8bdfe73be66b |
| C-16 AI accuracy monitoring | 0 | 0 | Pass | no auto-applied matches in this scenario |
| C-17 AI policy segregation of duties | 0 | 0 | Pass | 0 review decision(s); none by a policy author |
| C-37 Threshold invoicing completeness | 0 | 0 | Pass | no pay-as-you-go card customer reached a payment threshold |
| C-38 Marketplace disbursement reconciliation | 0 | 0 | Pass | no marketplace disbursements |
| C-39 Trial credits: no invoice, revenue or breakage | 0 | 0 | Pass | no trial credits |
| C-40 Card dunning within the grace period | 0 | 0 | Pass | no failed card charges |
| C-41 Plan changes are prospective | 0 | 0 | Pass | no plan changes |
| C-42 Metering completeness, product to invoice | 0 | 0 | Pass | no usage metered |
| C-43 Unbillable usage held, never dropped | 0 | 0 | Pass | every reading had a contract and a price |
| C-44 Daily meters never go quiet unnoticed | 0 | 0 | Pass | no daily meters in this scenario |
| C-45 Marketplace metering records accepted | 0 | 0 | Pass | no usage sent to a marketplace |
| C-46 Launch readiness before anything new bills | 0 | 0 | Pass | no new capabilities in this scenario |
| C-47 Unit conversion and rounding | 0 | 0 | Pass | no usage needed converting |
| C-48 Pre-bill review of usage invoices | 0 | 0 | Pass | review not switched on; 0 usage invoice(s) still tested against the contract price |
| C-49 Billing accuracy monitoring | 0 | 0 | Pass | 1 closed month(s), no credits for billing errors |

## Trial balance and balances at 2026-01-31

Total debits 18000.00 = total credits 18000.00: ties.

| Account | Balance |
|---|---|
| AccountsReceivable | 18000.00 |
| DeferredRevenue | 16717.81 |
| SubscriptionRevenue | 1282.19 |

## Aging at 2026-01-31

| Bucket | Amount |
|---|---|
| Current | 18000.00 |
| 1-30 | 0.00 |
| 31-60 | 0.00 |
| 61-90 | 0.00 |
| 90+ | 0.00 |

DSO (AR / trailing 90-day billings x 90): 90 days.

## Exceptions caught, flags and notes

| Date | Kind | Control | Reference | Detail |
|---|---|---|---|---|
| 2026-01-05 | control exception caught | C-01 | K1 | credit hold: exposure 25000.00 exceeds limit 20000.00 |
| 2026-01-05 | note |  |  | provision for K1 skipped: contract is on credit hold |
