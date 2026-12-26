# S27 - Spend alerts and committed-credit alerts (notifications only)

Result: **PASS**. Replayed through 2026-12-01.

An invoiced Scale customer sets a 2,000.00 monthly spend alert and buys 3,000.00 of committed credits. Daily usage: 10,000 unit-minutes (55.00) and 5,000 GB (October 3.87 a day, November 4.00), with a spike to 40,000 unit-minutes (220.00) from 11-27. Alerts are based on gross usage and reset each month; they never stop usage. October spend reaches 50% (1,000) on 10-17, 75% on 10-26 and 90% on 10-31 (1,825.00 for the month). The credits notify at 50% (1,500) on 10-26, 75% (2,250) on 11-08 and 90% (2,700) on 11-15. November spend reaches 50% on 11-17, 75% on 11-26, then the spike takes it past 90% on 11-28 and 100% on 11-29. October draws 1,825.00 from the credits (no invoice). November is 2,310.00 compute + 120.00 storage: the last 1,175.00 of credit goes to compute, leaving 1,135.00 compute and 120.00 storage to bill. Usage revenue to 12-01 = 1,825.00 + 2,430.00 = 4,255.00. The full alert list is in alerts.csv. Why it matters: customers on consumption pricing need early warning, and the warning must not change what is billed.

## Expected checks (7 of 7 passed)

| Check | Expected | Actual | Status |
|---|---|---|---|
| invoice K1-L1-2026-10 total | 3000.00 | 3000.00 | Pass |
| DeferredRevenue at 2026-10-31 | 1175.00 | 1175.00 | Pass |
| invoice K1-L2-2026-11 total | 1135.00 | 1135.00 | Pass |
| invoice K1-L3-2026-11 total | 120.00 | 120.00 | Pass |
| UsageRevenue at 2026-12-01 | 4255.00 | 4255.00 | Pass |
| DeferredRevenue at 2026-12-01 | 0.00 | 0.00 | Pass |
| AccountsReceivable at 2026-12-01 | 1255.00 | 1255.00 | Pass |

## Controls

| Control | Population | Exceptions caught | Result | Note |
|---|---|---|---|---|
| C-01 Credit check before activation | 1 | 0 | Pass | all contracts were within credit limit at signature |
| C-02 Invoices only from schedule or closed usage | 3 | 0 | Pass | every invoice traces to a schedule line or a closed usage period (also enforced by the compiler) |
| C-03 Every journal entry balances | 10 | 0 | Pass | debits equal credits on every posted entry |
| C-04 Usage deduplicated by event_id | 122 | 0 | Pass | no duplicate event_ids |
| C-05 Bank lines deduplicated; payment applied once | 1 | 0 | Pass | no duplicate bank lines |
| C-06 Usage rating recomputed | 4 | 0 | Pass | each usage and commit invoice recomputed from contract pricing |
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
| C-41 Plan changes are prospective | 0 | 0 | Pass | no plan changes |
| C-42 Metering completeness, product to invoice | 122 | 0 | Pass | 122 reading(s) received, each in one place; 0 product total(s) compared, 0 difference(s) flagged, 0 still open |
| C-43 Unbillable usage held, never dropped | 122 | 0 | Pass | every reading had a contract and a price |
| C-44 Daily meters never go quiet unnoticed | 0 | 0 | Pass | no daily meters in this scenario |
| C-45 Marketplace metering records accepted | 0 | 0 | Pass | no usage sent to a marketplace |
| C-46 Launch readiness before anything new bills | 0 | 0 | Pass | no new capabilities in this scenario |
| C-47 Unit conversion and rounding | 0 | 0 | Pass | no usage needed converting |
| C-48 Pre-bill review of usage invoices | 2 | 0 | Pass | review not switched on; 2 usage invoice(s) still tested against the contract price |
| C-49 Billing accuracy monitoring | 0 | 0 | Pass | 2 closed month(s), no credits for billing errors |

## Trial balance and balances at 2026-12-01

Total debits 4255.00 = total credits 4255.00: ties.

| Account | Balance |
|---|---|
| Cash | 3000.00 |
| AccountsReceivable | 1255.00 |
| UsageRevenue | 4255.00 |

## Aging at 2026-12-01

| Bucket | Amount |
|---|---|
| Current | 1255.00 |
| 1-30 | 0.00 |
| 31-60 | 0.00 |
| 61-90 | 0.00 |
| 90+ | 0.00 |

DSO (AR / trailing 90-day billings x 90): 26.5 days.
