# S23 - Pay-as-you-go card crosses the 1,000 and 5,000 payment thresholds

Result: **PASS**. Replayed through 2026-10-01.

A self-serve Scale customer pays by card. Compute runs 40,000 unit-minutes a day (220.00) for ten days, then 100,000 a day (550.00) during a load test. Card customers are invoiced whenever uninvoiced usage reaches the payment threshold: 1,000.00 at first, 5,000.00 after the first threshold invoice is paid, then 10,000.00. 2026-09-05: 5 x 220.00 = 1,100.00 reaches 1,000, so segment S1 is invoiced and charged that day. 2026-09-18: 5 x 220.00 + 8 x 550.00 = 5,500.00 reaches 5,000, so S2 is invoiced and charged. September 19-30 is 12 x 550.00 = 6,600.00, under the new 10,000 threshold, and bills at month end. Usage revenue = cash = 1,100.00 + 5,500.00 + 6,600.00 = 13,200.00; nothing is left in AR. Why it matters: a self-serve account cannot run up a month of unpaid usage; exposure is capped by the threshold, and the cap rises as the customer pays.

## Expected checks (6 of 6 passed)

| Check | Expected | Actual | Status |
|---|---|---|---|
| invoice K1-L1-2026-09-S1 total | 1100.00 | 1100.00 | Pass |
| invoice K1-L1-2026-09-S2 total | 5500.00 | 5500.00 | Pass |
| invoice K1-L1-2026-09 total | 6600.00 | 6600.00 | Pass |
| UsageRevenue at 2026-10-01 | 13200.00 | 13200.00 | Pass |
| Cash at 2026-10-01 | 13200.00 | 13200.00 | Pass |
| AccountsReceivable at 2026-10-01 | 0.00 | 0.00 | Pass |

## Controls

| Control | Population | Exceptions caught | Result | Note |
|---|---|---|---|---|
| C-01 Credit check before activation | 1 | 0 | Pass | all contracts were within credit limit at signature |
| C-02 Invoices only from schedule or closed usage | 3 | 0 | Pass | every invoice traces to a schedule line or a closed usage period (also enforced by the compiler) |
| C-03 Every journal entry balances | 12 | 0 | Pass | debits equal credits on every posted entry |
| C-04 Usage deduplicated by event_id | 30 | 0 | Pass | no duplicate event_ids |
| C-05 Bank lines deduplicated; payment applied once | 3 | 0 | Pass | no duplicate bank lines |
| C-06 Usage rating recomputed | 3 | 0 | Pass | each usage and commit invoice recomputed from contract pricing |
| C-07 Usage cutoff | 30 | 0 | Pass | no usage arrived after its period closed |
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
| C-37 Threshold invoicing completeness | 2 | 2 | Pass | 2 threshold crossing(s), each invoiced the same day and due on receipt |
| C-38 Marketplace disbursement reconciliation | 0 | 0 | Pass | no marketplace disbursements |
| C-39 Trial credits: no invoice, revenue or breakage | 0 | 0 | Pass | no trial credits |
| C-40 Card dunning within the grace period | 0 | 0 | Pass | no failed card charges |
| C-41 Plan changes are prospective | 0 | 0 | Pass | no plan changes |
| C-42 Metering completeness, product to invoice | 30 | 0 | Pass | 30 reading(s) received, each in one place; 0 product total(s) compared, 0 difference(s) flagged, 0 still open |
| C-43 Unbillable usage held, never dropped | 30 | 0 | Pass | every reading had a contract and a price |
| C-44 Daily meters never go quiet unnoticed | 0 | 0 | Pass | no daily meters in this scenario |
| C-45 Marketplace metering records accepted | 0 | 0 | Pass | no usage sent to a marketplace |
| C-46 Launch readiness before anything new bills | 0 | 0 | Pass | no new capabilities in this scenario |
| C-47 Unit conversion and rounding | 0 | 0 | Pass | no usage needed converting |
| C-48 Pre-bill review of usage invoices | 3 | 0 | Pass | review not switched on; 3 usage invoice(s) still tested against the contract price |
| C-49 Billing accuracy monitoring | 0 | 0 | Pass | 1 closed month(s), no credits for billing errors |

## Trial balance and balances at 2026-10-01

Total debits 13200.00 = total credits 13200.00: ties.

| Account | Balance |
|---|---|
| Cash | 13200.00 |
| UsageRevenue | 13200.00 |

## Aging at 2026-10-01

| Bucket | Amount |
|---|---|
| Current | 0.00 |
| 1-30 | 0.00 |
| 31-60 | 0.00 |
| 61-90 | 0.00 |
| 90+ | 0.00 |

DSO (AR / trailing 90-day billings x 90): 0 days.
