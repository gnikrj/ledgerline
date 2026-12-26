# S22 - Plan upgrade mid-month: Basic to Scale, then a back-dated request

Result: **PASS**. Replayed through 2026-08-01.

An invoiced customer (net 30) runs 5,000 compute-unit-minutes and keeps 2,000 GB every day. On 2026-06-15 they upgrade compute from Basic (0.0040) to Scale (0.0055). The engine cuts June at the change: 2026-06-01 to 06-14 is segment S1, invoiced 2026-06-15: compute 70,000 x 0.0040 = 280.00; storage 28,000 GB-days / 30 x 0.024 = 22.40. The rest of June bills at month end at Scale: compute 80,000 x 0.0055 = 440.00; storage 32,000 / 30 x 0.024 = 25.60. Storage is daily-average, so the cut does not change it: 22.40 + 25.60 = 48.00 = 2,000 GB x 0.024. On 2026-07-10 the customer asks for Enterprise (0.0070) back-dated to 07-01. Plan changes are prospective (C-41 logs the request), so it applies from 07-10: July 1-9 at Scale is S1: compute 45,000 x 0.0055 = 247.50; storage 18,000 / 31 x 0.024 = 13.94. July 10-31 at Enterprise: compute 110,000 x 0.0070 = 770.00; storage 44,000 / 31 x 0.024 = 34.06. The June S1 invoices (302.40) are paid 07-15. Usage revenue to 06-30 = 768.00; to 08-01 = 768.00 + 247.50 + 13.94 + 770.00 + 34.06 = 1,833.50. Open AR = 440.00 + 25.60 + 247.50 + 13.94 + 770.00 + 34.06 = 1,531.10. Why it matters: a customer is billed the old rate for the days before an upgrade and the new rate after, never a new rate on old days.

## Expected checks (12 of 12 passed)

| Check | Expected | Actual | Status |
|---|---|---|---|
| invoice K1-L1-2026-06-S1 total | 280.00 | 280.00 | Pass |
| invoice K1-L2-2026-06-S1 total | 22.40 | 22.40 | Pass |
| invoice K1-L1-2026-06 total | 440.00 | 440.00 | Pass |
| invoice K1-L2-2026-06 total | 25.60 | 25.60 | Pass |
| UsageRevenue at 2026-06-30 | 768.00 | 768.00 | Pass |
| invoice K1-L1-2026-07-S1 total | 247.50 | 247.50 | Pass |
| invoice K1-L2-2026-07-S1 total | 13.94 | 13.94 | Pass |
| invoice K1-L1-2026-07 total | 770.00 | 770.00 | Pass |
| invoice K1-L2-2026-07 total | 34.06 | 34.06 | Pass |
| UsageRevenue at 2026-08-01 | 1833.50 | 1833.50 | Pass |
| AccountsReceivable at 2026-08-01 | 1531.10 | 1531.10 | Pass |
| C-41 exceptions | 1 | 1 | Pass |

## Controls

| Control | Population | Exceptions caught | Result | Note |
|---|---|---|---|---|
| C-01 Credit check before activation | 1 | 0 | Pass | all contracts were within credit limit at signature |
| C-02 Invoices only from schedule or closed usage | 8 | 0 | Pass | every invoice traces to a schedule line or a closed usage period (also enforced by the compiler) |
| C-03 Every journal entry balances | 18 | 0 | Pass | debits equal credits on every posted entry |
| C-04 Usage deduplicated by event_id | 122 | 0 | Pass | no duplicate event_ids |
| C-05 Bank lines deduplicated; payment applied once | 1 | 0 | Pass | no duplicate bank lines |
| C-06 Usage rating recomputed | 8 | 0 | Pass | each usage and commit invoice recomputed from contract pricing |
| C-07 Usage cutoff | 122 | 0 | Pass | no usage arrived after its period closed |
| C-08 Roll-forwards tie to the GL | 9 | 0 | Pass | beginning + additions - releases = ending, and ending = GL, for DeferredRevenue, UnbilledReceivable and AR |
| C-09 Write-off segregation of duties | 0 | 0 | Pass | 0 same-person write-off(s) rejected; 0 valid write-off(s) posted |
| C-10 Report completeness and accuracy (IPE) | 4 | 0 | Pass | aging, deductions, unapplied cash and invoice register each agree to the GL |
| C-11 Ratable schedules sum to contract value | 0 | 0 | Pass | cumulative method: schedules never exceed, and finish exactly at, the allocated price |
| C-12 Trial balance ties at period end | 3 | 0 | Pass | total debits equal total credits at every period end |
| C-13 AI auto-apply gate | 0 | 0 | Pass | 0 suggestion(s) routed to human review; only in-policy suggestions auto-applied |
| C-14 AI audit trail | 0 | 0 | Pass | every suggestion logged with model, prompt version, confidence, rationale, gate result and outcome |
| C-15 AI policy change management | 1 | 0 | Pass | policy 2026-12-01 (controls/ai_policy.json); SHA-256 a76189ddb50e5a89fc3b0124ec4e44d428dd5f291f04b207caec8bdfe73be66b |
| C-16 AI accuracy monitoring | 0 | 0 | Pass | no auto-applied matches in this scenario |
| C-17 AI policy segregation of duties | 0 | 0 | Pass | 0 review decision(s); none by a policy author |
| C-37 Threshold invoicing completeness | 0 | 0 | Pass | no pay-as-you-go card customer reached a payment threshold |
| C-38 Marketplace disbursement reconciliation | 0 | 0 | Pass | no marketplace disbursements |
| C-39 Trial credits: no invoice, revenue or breakage | 0 | 0 | Pass | no trial credits |
| C-40 Card dunning within the grace period | 0 | 0 | Pass | no failed card charges |
| C-41 Plan changes are prospective | 4 | 1 | Pass | 2 plan change(s); 4 invoice(s) on changed lines each rated at the plan in force for its dates; 1 back-dated request(s) applied prospectively |
| C-42 Metering completeness, product to invoice | 122 | 0 | Pass | 122 reading(s) received, each in one place; 0 product total(s) compared, 0 difference(s) flagged, 0 still open |
| C-43 Unbillable usage held, never dropped | 122 | 0 | Pass | every reading had a contract and a price |
| C-44 Daily meters never go quiet unnoticed | 0 | 0 | Pass | no daily meters in this scenario |
| C-45 Marketplace metering records accepted | 0 | 0 | Pass | no usage sent to a marketplace |
| C-46 Launch readiness before anything new bills | 0 | 0 | Pass | no new capabilities in this scenario |
| C-47 Unit conversion and rounding | 0 | 0 | Pass | no usage needed converting |
| C-48 Pre-bill review of usage invoices | 8 | 0 | Pass | review not switched on; 8 usage invoice(s) still tested against the contract price |
| C-49 Billing accuracy monitoring | 0 | 0 | Pass | 2 closed month(s), no credits for billing errors |

## Trial balance and balances at 2026-08-01

Total debits 1833.50 = total credits 1833.50: ties.

| Account | Balance |
|---|---|
| Cash | 302.40 |
| AccountsReceivable | 1531.10 |
| UsageRevenue | 1833.50 |

## Aging at 2026-08-01

| Bucket | Amount |
|---|---|
| Current | 1065.50 |
| 1-30 | 465.60 |
| 31-60 | 0.00 |
| 61-90 | 0.00 |
| 90+ | 0.00 |

DSO (AR / trailing 90-day billings x 90): 75.2 days.

## Exceptions caught, flags and notes

| Date | Kind | Control | Reference | Detail |
|---|---|---|---|---|
| 2026-07-10 | control exception caught | C-41 | K1-L1 | plan change to Enterprise requested back-dated to 2026-07-01; applied prospectively from 2026-07-10 |
