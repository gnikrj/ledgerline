# S20 - Month in the life: subscription, usage, short-pay and unapplied cash across three customers

Result: **PASS**. Replayed through 2026-03-31.

Three customers over January to March 2026, with every flow type in one run. Alder Creek Dental: annual subscription 12000.00, invoiced 2026-01-01 and paid 2026-01-28. Revenue to 2026-03-31 = 12000.00 x 90 / 365 = 2958.90, so DeferredRevenue = 12000.00 - 2958.90 = 9041.10. Blue Mesa Analytics: usage at 0.05 per query, invoiced at each close. Jan 40000 x 0.05 = 2000.00; Feb 30000 x 0.05 = 1500.00; Mar 20000 x 0.05 = 1000.00; UsageRevenue = 4500.00. The January payment of 1800.00 (reason rate_dispute, 2026-02-20) leaves a 200.00 short-pay in DeductionsReceivable. February and March are open, so AR = 1500.00 + 1000.00 = 2500.00. Cobalt Ridge Logistics: 9000.00 monthly in advance for 2026-01-01 to 2026-03-31 (90 days), 3000.00 per invoice. Revenue is 100.00 per day: Jan 3100.00, Feb 2800.00, Mar 3100.00, total 9000.00. January is paid 2026-01-30. February and March are open, so AR = 6000.00. A 1500.00 payment on 2026-03-05 arrives with no remittance and stays in UnappliedCash. Totals at 2026-03-31: AR = 2500.00 + 6000.00 = 8500.00; DeductionsReceivable = 200.00; UnappliedCash = 1500.00; Cash = 12000.00 + 1800.00 + 3000.00 + 1500.00 = 18300.00; DeferredRevenue = 9041.10; SubscriptionRevenue = 2958.90 + 9000.00 = 11958.90; UsageRevenue = 4500.00. Check: assets 18300.00 + 8500.00 + 200.00 = 27000.00; liabilities and revenue 9041.10 + 1500.00 + 11958.90 + 4500.00 = 27000.00. Why it matters: in a normal month every flow runs at once. The balances must tie together, and each exception (short-pay, unapplied cash) must sit in the right account.

## Expected checks (16 of 16 passed)

| Check | Expected | Actual | Status |
|---|---|---|---|
| invoice K1-L1-2026-01 total | 12000.00 | 12000.00 | Pass |
| invoice K2-L1-2026-01 total | 2000.00 | 2000.00 | Pass |
| invoice K3-L1-2026-01 total | 3000.00 | 3000.00 | Pass |
| invoice K2-L1-2026-03 total | 1000.00 | 1000.00 | Pass |
| invoice K3-L1-2026-03 total | 3000.00 | 3000.00 | Pass |
| AccountsReceivable at 2026-03-31 | 8500.00 | 8500.00 | Pass |
| DeductionsReceivable at 2026-03-31 | 200.00 | 200.00 | Pass |
| UnappliedCash at 2026-03-31 | 1500.00 | 1500.00 | Pass |
| Cash at 2026-03-31 | 18300.00 | 18300.00 | Pass |
| UnbilledReceivable at 2026-03-31 | 0.00 | 0.00 | Pass |
| DeferredRevenue at 2026-03-31 | 9041.10 | 9041.10 | Pass |
| SubscriptionRevenue at 2026-03-31 | 11958.90 | 11958.90 | Pass |
| UsageRevenue at 2026-03-31 | 4500.00 | 4500.00 | Pass |
| contract K1 status | active | active | Pass |
| contract K2 status | active | active | Pass |
| contract K3 status | active | active | Pass |

## Controls

| Control | Population | Exceptions caught | Result | Note |
|---|---|---|---|---|
| C-01 Credit check before activation | 3 | 0 | Pass | all contracts were within credit limit at signature |
| C-02 Invoices only from schedule or closed usage | 7 | 0 | Pass | every invoice traces to a schedule line or a closed usage period (also enforced by the compiler) |
| C-03 Every journal entry balances | 24 | 0 | Pass | debits equal credits on every posted entry |
| C-04 Usage deduplicated by event_id | 3 | 0 | Pass | no duplicate event_ids |
| C-05 Bank lines deduplicated; payment applied once | 4 | 0 | Pass | no duplicate bank lines |
| C-06 Usage rating recomputed | 3 | 0 | Pass | each usage and commit invoice recomputed from contract pricing |
| C-07 Usage cutoff | 3 | 0 | Pass | no usage arrived after its period closed |
| C-08 Roll-forwards tie to the GL | 9 | 0 | Pass | beginning + additions - releases = ending, and ending = GL, for DeferredRevenue, UnbilledReceivable and AR |
| C-09 Write-off segregation of duties | 0 | 0 | Pass | 0 same-person write-off(s) rejected; 0 valid write-off(s) posted |
| C-10 Report completeness and accuracy (IPE) | 4 | 0 | Pass | aging, deductions, unapplied cash and invoice register each agree to the GL |
| C-11 Ratable schedules sum to contract value | 2 | 0 | Pass | cumulative method: schedules never exceed, and finish exactly at, the allocated price |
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
| C-42 Metering completeness, product to invoice | 3 | 0 | Pass | 3 reading(s) received, each in one place; 0 product total(s) compared, 0 difference(s) flagged, 0 still open |
| C-43 Unbillable usage held, never dropped | 3 | 0 | Pass | every reading had a contract and a price |
| C-44 Daily meters never go quiet unnoticed | 0 | 0 | Pass | no daily meters in this scenario |
| C-45 Marketplace metering records accepted | 0 | 0 | Pass | no usage sent to a marketplace |
| C-46 Launch readiness before anything new bills | 0 | 0 | Pass | no new capabilities in this scenario |
| C-47 Unit conversion and rounding | 0 | 0 | Pass | no usage needed converting |
| C-48 Pre-bill review of usage invoices | 3 | 0 | Pass | review not switched on; 3 usage invoice(s) still tested against the contract price |
| C-49 Billing accuracy monitoring | 0 | 0 | Pass | 3 closed month(s), no credits for billing errors |

## Trial balance and balances at 2026-03-31

Total debits 27000.00 = total credits 27000.00: ties.

| Account | Balance |
|---|---|
| Cash | 18300.00 |
| AccountsReceivable | 8500.00 |
| DeductionsReceivable | 200.00 |
| DeferredRevenue | 9041.10 |
| UnappliedCash | 1500.00 |
| SubscriptionRevenue | 11958.90 |
| UsageRevenue | 4500.00 |

## Aging at 2026-03-31

| Bucket | Amount |
|---|---|
| Current | 4000.00 |
| 1-30 | 4500.00 |
| 31-60 | 0.00 |
| 61-90 | 0.00 |
| 90+ | 0.00 |

DSO (AR / trailing 90-day billings x 90): 30.7 days.

## Exceptions caught, flags and notes

| Date | Kind | Control | Reference | Detail |
|---|---|---|---|---|
| 2026-02-20 | note |  |  | short-pay on K2-L1-2026-01: 200.00 moved to deductions, reason rate_dispute (code PRICING) |
