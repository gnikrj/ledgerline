# S03 - Usage in arrears with tiered (graduated) pricing

Result: **PASS**. Replayed through 2026-02-28.

Metered API usage billed monthly in arrears at close, with two graduated tiers: the first 1,000,000 units at 0.001, the rest at 0.0008. January: 1200000 + 800000 = 2000000 units. 1000000 x 0.001 = 1000.00 plus 1000000 x 0.0008 = 800.00 gives invoice K1-L1-2026-01 = 1800.00. February: 700000 + 500000 = 1200000 units. 1000000 x 0.001 = 1000.00 plus 200000 x 0.0008 = 160.00 gives invoice K1-L1-2026-02 = 1160.00. UsageRevenue to 2026-02-28 = 1800.00 + 1160.00 = 2960.00. UnbilledReceivable nets to 0.00 once each month is invoiced. The January invoice is paid 2026-02-27, so AR at 2026-02-28 = 1160.00. Why it matters: a common rating error is applying the top-tier price to every unit; for January that would give 2000000 x 0.0008 = 1600.00, which is wrong.

## Expected checks (5 of 5 passed)

| Check | Expected | Actual | Status |
|---|---|---|---|
| invoice K1-L1-2026-01 total | 1800.00 | 1800.00 | Pass |
| invoice K1-L1-2026-02 total | 1160.00 | 1160.00 | Pass |
| UsageRevenue at 2026-02-28 | 2960.00 | 2960.00 | Pass |
| UnbilledReceivable at 2026-02-28 | 0.00 | 0.00 | Pass |
| AccountsReceivable at 2026-02-28 | 1160.00 | 1160.00 | Pass |

## Controls

| Control | Population | Exceptions caught | Result | Note |
|---|---|---|---|---|
| C-01 Credit check before activation | 1 | 0 | Pass | all contracts were within credit limit at signature |
| C-02 Invoices only from schedule or closed usage | 2 | 0 | Pass | every invoice traces to a schedule line or a closed usage period (also enforced by the compiler) |
| C-03 Every journal entry balances | 6 | 0 | Pass | debits equal credits on every posted entry |
| C-04 Usage deduplicated by event_id | 4 | 0 | Pass | no duplicate event_ids |
| C-05 Bank lines deduplicated; payment applied once | 1 | 0 | Pass | no duplicate bank lines |
| C-06 Usage rating recomputed | 2 | 0 | Pass | each usage and commit invoice recomputed from contract pricing |
| C-07 Usage cutoff | 4 | 0 | Pass | no usage arrived after its period closed |
| C-08 Roll-forwards tie to the GL | 6 | 0 | Pass | beginning + additions - releases = ending, and ending = GL, for DeferredRevenue, UnbilledReceivable and AR |
| C-09 Write-off segregation of duties | 0 | 0 | Pass | 0 same-person write-off(s) rejected; 0 valid write-off(s) posted |
| C-10 Report completeness and accuracy (IPE) | 4 | 0 | Pass | aging, deductions, unapplied cash and invoice register each agree to the GL |
| C-11 Ratable schedules sum to contract value | 0 | 0 | Pass | cumulative method: schedules never exceed, and finish exactly at, the allocated price |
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
| C-42 Metering completeness, product to invoice | 4 | 0 | Pass | 4 reading(s) received, each in one place; 0 product total(s) compared, 0 difference(s) flagged, 0 still open |
| C-43 Unbillable usage held, never dropped | 4 | 0 | Pass | every reading had a contract and a price |
| C-44 Daily meters never go quiet unnoticed | 0 | 0 | Pass | no daily meters in this scenario |
| C-45 Marketplace metering records accepted | 0 | 0 | Pass | no usage sent to a marketplace |
| C-46 Launch readiness before anything new bills | 0 | 0 | Pass | no new capabilities in this scenario |
| C-47 Unit conversion and rounding | 0 | 0 | Pass | no usage needed converting |
| C-48 Pre-bill review of usage invoices | 2 | 0 | Pass | review not switched on; 2 usage invoice(s) still tested against the contract price |
| C-49 Billing accuracy monitoring | 0 | 0 | Pass | 2 closed month(s), no credits for billing errors |

## Trial balance and balances at 2026-02-28

Total debits 2960.00 = total credits 2960.00: ties.

| Account | Balance |
|---|---|
| Cash | 1800.00 |
| AccountsReceivable | 1160.00 |
| UsageRevenue | 2960.00 |

## Aging at 2026-02-28

| Bucket | Amount |
|---|---|
| Current | 1160.00 |
| 1-30 | 0.00 |
| 31-60 | 0.00 |
| 61-90 | 0.00 |
| 90+ | 0.00 |

DSO (AR / trailing 90-day billings x 90): 35.3 days.
