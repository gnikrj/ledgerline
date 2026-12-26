# S09 - Short-pay with a reason, then dispute resolved as a credit

Result: **PASS**. Replayed through 2026-02-28.

Invoice K1-L1-2026-01 = 12000.00 (annual subscription, net 30). Oakmont Logistics remits 11400.00 with reason seat_count_short_pay. The 600.00 residual goes to DeductionsReceivable with the reason code kept, and AR clears: 12000.00 - 11400.00 - 600.00 = 0.00. DeductionsReceivable at 2026-02-05 = 600.00. The customer disputes the residual on 2026-02-10. On 2026-02-20 the dispute is resolved as a credit for 600.00, which clears the deduction: 600.00 - 600.00 = 0.00 at 2026-02-28, with the credit contra to the original subscription revenue. Why it matters: a short-pay must not sit in AR, where it inflates aging. Every deduction needs a reason and a documented resolution.

## Expected checks (4 of 4 passed)

| Check | Expected | Actual | Status |
|---|---|---|---|
| invoice K1-L1-2026-01 total | 12000.00 | 12000.00 | Pass |
| DeductionsReceivable at 2026-02-05 | 600.00 | 600.00 | Pass |
| DeductionsReceivable at 2026-02-28 | 0.00 | 0.00 | Pass |
| AccountsReceivable at 2026-02-28 | 0.00 | 0.00 | Pass |

## Controls

| Control | Population | Exceptions caught | Result | Note |
|---|---|---|---|---|
| C-01 Credit check before activation | 1 | 0 | Pass | all contracts were within credit limit at signature |
| C-02 Invoices only from schedule or closed usage | 1 | 0 | Pass | every invoice traces to a schedule line or a closed usage period (also enforced by the compiler) |
| C-03 Every journal entry balances | 7 | 0 | Pass | debits equal credits on every posted entry |
| C-04 Usage deduplicated by event_id | 0 | 0 | Pass | no duplicate event_ids |
| C-05 Bank lines deduplicated; payment applied once | 1 | 0 | Pass | no duplicate bank lines |
| C-06 Usage rating recomputed | 0 | 0 | Pass | each usage and commit invoice recomputed from contract pricing |
| C-07 Usage cutoff | 0 | 0 | Pass | no usage arrived after its period closed |
| C-08 Roll-forwards tie to the GL | 6 | 0 | Pass | beginning + additions - releases = ending, and ending = GL, for DeferredRevenue, UnbilledReceivable and AR |
| C-09 Write-off segregation of duties | 0 | 0 | Pass | 0 same-person write-off(s) rejected; 0 valid write-off(s) posted |
| C-10 Report completeness and accuracy (IPE) | 4 | 0 | Pass | aging, deductions, unapplied cash and invoice register each agree to the GL |
| C-11 Ratable schedules sum to contract value | 1 | 0 | Pass | cumulative method: schedules never exceed, and finish exactly at, the allocated price |
| C-12 Trial balance ties at period end | 2 | 0 | Pass | total debits equal total credits at every period end |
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
| C-49 Billing accuracy monitoring | 1 | 0 | Pass | 2 closed month(s), no credits for billing errors |

## Trial balance and balances at 2026-02-28

Total debits 11400.00 = total credits 11400.00: ties.

| Account | Balance |
|---|---|
| Cash | 11400.00 |
| DeferredRevenue | 10191.78 |
| SubscriptionRevenue | 1208.22 |

## Aging at 2026-02-28

| Bucket | Amount |
|---|---|
| Current | 0.00 |
| 1-30 | 0.00 |
| 31-60 | 0.00 |
| 61-90 | 0.00 |
| 90+ | 0.00 |

DSO (AR / trailing 90-day billings x 90): 0 days.

## Exceptions caught, flags and notes

| Date | Kind | Control | Reference | Detail |
|---|---|---|---|---|
| 2026-02-02 | note |  |  | short-pay on K1-L1-2026-01: 600.00 moved to deductions, reason seat_count_short_pay (code QUANTITY) |
