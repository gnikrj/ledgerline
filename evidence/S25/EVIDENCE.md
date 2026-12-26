# S25 - AWS Marketplace commit: credits first, then overage, paid net of fee

Result: **PASS**. Replayed through 2026-05-05.

A customer buys a 24,000.00 annual commit through AWS Marketplace (fee 3%). The marketplace bills the customer and pays the seller; the seller is the principal, so revenue is gross and the fee is a selling cost accrued when each invoice is issued. The customer's own credit limit (10,000) is not applied because AWS carries the collection risk. Usage on Enterprise: 42,000 unit-minutes a day (0.0070) and 20,000 GB kept (480.00 a month). The commit invoice (24,000.00, fee 720.00) is disbursed 02-05 at 23,280.00. January draws 9,114.00 + 480.00 from the credits, February 8,232.00 + 480.00, leaving 5,694.00. March compute is 9,114.00: 5,694.00 from credits and 3,420.00 billed as overage (fee 102.60); March storage 480.00 is billed (fee 14.40). April bills 8,820.00 (fee 264.60) and 480.00 (fee 14.40). On 05-05 AWS pays 3,700.00 for the March invoices, which should have been 3,420.00 - 102.60 + 480.00 - 14.40 = 3,783.00: 83.00 short. The compute invoice is settled; 382.60 goes to the storage invoice, which keeps 97.40 open with its fee still accrued, and C-38 flags the difference. Usage revenue = 9,594 + 8,712 + 9,594 + 9,300 = 37,200.00. Fees = 720.00 + 102.60 + 14.40 + 264.60 + 14.40 = 1,116.00, of which 293.40 is still accrued. AR = 97.40 + 8,820.00 + 480.00 = 9,397.40. Why it matters: marketplace cash arrives net, so it only reconciles if the fee was booked when the invoice was.

## Expected checks (12 of 12 passed)

| Check | Expected | Actual | Status |
|---|---|---|---|
| invoice K1-L1-2026-01 total | 24000.00 | 24000.00 | Pass |
| DeferredRevenue at 2026-02-28 | 5694.00 | 5694.00 | Pass |
| invoice K1-L2-2026-03 total | 3420.00 | 3420.00 | Pass |
| invoice K1-L3-2026-03 total | 480.00 | 480.00 | Pass |
| invoice K1-L2-2026-04 total | 8820.00 | 8820.00 | Pass |
| UsageRevenue at 2026-05-05 | 37200.00 | 37200.00 | Pass |
| MarketplaceFees at 2026-05-05 | 1116.00 | 1116.00 | Pass |
| AccruedMarketplaceFees at 2026-05-05 | 293.40 | 293.40 | Pass |
| Cash at 2026-05-05 | 26980.00 | 26980.00 | Pass |
| AccountsReceivable at 2026-05-05 | 9397.40 | 9397.40 | Pass |
| C-38 exceptions | 1 | 1 | Pass |
| contract K1 status | active | active | Pass |

## Controls

| Control | Population | Exceptions caught | Result | Note |
|---|---|---|---|---|
| C-01 Credit check before activation | 1 | 0 | Pass | all contracts were within credit limit at signature |
| C-02 Invoices only from schedule or closed usage | 5 | 0 | Pass | every invoice traces to a schedule line or a closed usage period (also enforced by the compiler) |
| C-03 Every journal entry balances | 21 | 0 | Pass | debits equal credits on every posted entry |
| C-04 Usage deduplicated by event_id | 240 | 0 | Pass | no duplicate event_ids |
| C-05 Bank lines deduplicated; payment applied once | 2 | 0 | Pass | no duplicate bank lines |
| C-06 Usage rating recomputed | 8 | 0 | Pass | each usage and commit invoice recomputed from contract pricing |
| C-07 Usage cutoff | 240 | 0 | Pass | no usage arrived after its period closed |
| C-08 Roll-forwards tie to the GL | 15 | 0 | Pass | beginning + additions - releases = ending, and ending = GL, for DeferredRevenue, UnbilledReceivable and AR |
| C-09 Write-off segregation of duties | 0 | 0 | Pass | 0 same-person write-off(s) rejected; 0 valid write-off(s) posted |
| C-10 Report completeness and accuracy (IPE) | 4 | 0 | Pass | aging, deductions, unapplied cash and invoice register each agree to the GL |
| C-11 Ratable schedules sum to contract value | 0 | 0 | Pass | cumulative method: schedules never exceed, and finish exactly at, the allocated price |
| C-12 Trial balance ties at period end | 5 | 0 | Pass | total debits equal total credits at every period end |
| C-13 AI auto-apply gate | 0 | 0 | Pass | 0 suggestion(s) routed to human review; only in-policy suggestions auto-applied |
| C-14 AI audit trail | 0 | 0 | Pass | every suggestion logged with model, prompt version, confidence, rationale, gate result and outcome |
| C-15 AI policy change management | 1 | 0 | Pass | policy 2026-12-01 (controls/ai_policy.json); SHA-256 a76189ddb50e5a89fc3b0124ec4e44d428dd5f291f04b207caec8bdfe73be66b |
| C-16 AI accuracy monitoring | 0 | 0 | Pass | no auto-applied matches in this scenario |
| C-17 AI policy segregation of duties | 0 | 0 | Pass | 0 review decision(s); none by a policy author |
| C-37 Threshold invoicing completeness | 0 | 0 | Pass | no pay-as-you-go card customer reached a payment threshold |
| C-38 Marketplace disbursement reconciliation | 2 | 1 | Pass | 1 disbursement(s) did not equal invoices less fees; difference left open and listed |
| C-39 Trial credits: no invoice, revenue or breakage | 0 | 0 | Pass | no trial credits |
| C-40 Card dunning within the grace period | 0 | 0 | Pass | no failed card charges |
| C-41 Plan changes are prospective | 0 | 0 | Pass | no plan changes |
| C-42 Metering completeness, product to invoice | 240 | 0 | Pass | 240 reading(s) received, each in one place; 0 product total(s) compared, 0 difference(s) flagged, 0 still open |
| C-43 Unbillable usage held, never dropped | 240 | 0 | Pass | every reading had a contract and a price |
| C-44 Daily meters never go quiet unnoticed | 0 | 0 | Pass | no daily meters in this scenario |
| C-45 Marketplace metering records accepted | 240 | 0 | Pass | 240 daily record(s) sent; 0 rejection(s) flagged, 0 not yet accepted |
| C-46 Launch readiness before anything new bills | 0 | 0 | Pass | no new capabilities in this scenario |
| C-47 Unit conversion and rounding | 0 | 0 | Pass | no usage needed converting |
| C-48 Pre-bill review of usage invoices | 4 | 0 | Pass | review not switched on; 4 usage invoice(s) still tested against the contract price |
| C-49 Billing accuracy monitoring | 0 | 0 | Pass | 4 closed month(s), no credits for billing errors |

## Trial balance and balances at 2026-05-05

Total debits 37493.40 = total credits 37493.40: ties.

| Account | Balance |
|---|---|
| Cash | 26980.00 |
| AccountsReceivable | 9397.40 |
| UsageRevenue | 37200.00 |
| MarketplaceFees | 1116.00 |
| AccruedMarketplaceFees | 293.40 |

## Aging at 2026-05-05

| Bucket | Amount |
|---|---|
| Current | 9397.40 |
| 1-30 | 0.00 |
| 31-60 | 0.00 |
| 61-90 | 0.00 |
| 90+ | 0.00 |

DSO (AR / trailing 90-day billings x 90): 64.1 days.

## Exceptions caught, flags and notes

| Date | Kind | Control | Reference | Detail |
|---|---|---|---|---|
| 2026-01-01 | note |  |  | K1: marketplace-billed, end-customer credit limit not applied |
| 2026-05-05 | control exception caught | C-38 | AWS-2026-05 | AWS paid 3700.00; invoices less fees come to 3783.00 (short by 83.00); difference left in AR or unapplied |
