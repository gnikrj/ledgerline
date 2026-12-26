# S26 - Switch from Google Cloud Marketplace to card mid-month

Result: **PASS**. Replayed through 2026-08-05.

A Scale customer billed through Google Cloud Marketplace (fee 3%) moves to paying by card on 2026-07-20. Usage before the switch stays with the marketplace, so the engine cuts July there. Segment S1 (07-01 to 07-19), invoiced to the marketplace on 07-20: compute 152,000 x 0.0055 = 836.00 (fee 25.08); storage 19,000 GB-days / 31 x 0.024 = 14.71 (fee 0.44). The rest of July is billed to the card at month end and charged on 08-01: compute 96,000 x 0.0055 = 528.00; storage 12,000 / 31 x 0.024 = 9.29. Storage still totals 24.00 (1,000 GB x 0.024). The marketplace pays 836.00 - 25.08 + 14.71 - 0.44 = 825.19 on 08-05, which reconciles. Cash = 825.19 + 537.29 = 1,362.48; usage revenue 836.00 + 528.00 + 24.00 = 1,388.00; fees 25.52; nothing open. Why it matters: when the payer changes mid-month, each payer is billed exactly for its own days.

## Expected checks (10 of 10 passed)

| Check | Expected | Actual | Status |
|---|---|---|---|
| invoice K1-L1-2026-07-S1 total | 836.00 | 836.00 | Pass |
| invoice K1-L2-2026-07-S1 total | 14.71 | 14.71 | Pass |
| invoice K1-L1-2026-07 total | 528.00 | 528.00 | Pass |
| invoice K1-L2-2026-07 total | 9.29 | 9.29 | Pass |
| UsageRevenue at 2026-08-05 | 1388.00 | 1388.00 | Pass |
| MarketplaceFees at 2026-08-05 | 25.52 | 25.52 | Pass |
| AccruedMarketplaceFees at 2026-08-05 | 0.00 | 0.00 | Pass |
| Cash at 2026-08-05 | 1362.48 | 1362.48 | Pass |
| AccountsReceivable at 2026-08-05 | 0.00 | 0.00 | Pass |
| C-38 exceptions | 0 | 0 | Pass |

## Controls

| Control | Population | Exceptions caught | Result | Note |
|---|---|---|---|---|
| C-01 Credit check before activation | 1 | 0 | Pass | all contracts were within credit limit at signature |
| C-02 Invoices only from schedule or closed usage | 4 | 0 | Pass | every invoice traces to a schedule line or a closed usage period (also enforced by the compiler) |
| C-03 Every journal entry balances | 15 | 0 | Pass | debits equal credits on every posted entry |
| C-04 Usage deduplicated by event_id | 62 | 0 | Pass | no duplicate event_ids |
| C-05 Bank lines deduplicated; payment applied once | 3 | 0 | Pass | no duplicate bank lines |
| C-06 Usage rating recomputed | 4 | 0 | Pass | each usage and commit invoice recomputed from contract pricing |
| C-07 Usage cutoff | 62 | 0 | Pass | no usage arrived after its period closed |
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
| C-38 Marketplace disbursement reconciliation | 1 | 0 | Pass | 1 disbursement(s) equal invoices less marketplace fees |
| C-39 Trial credits: no invoice, revenue or breakage | 0 | 0 | Pass | no trial credits |
| C-40 Card dunning within the grace period | 0 | 0 | Pass | no failed card charges |
| C-41 Plan changes are prospective | 0 | 0 | Pass | no plan changes |
| C-42 Metering completeness, product to invoice | 62 | 0 | Pass | 62 reading(s) received, each in one place; 0 product total(s) compared, 0 difference(s) flagged, 0 still open |
| C-43 Unbillable usage held, never dropped | 62 | 0 | Pass | every reading had a contract and a price |
| C-44 Daily meters never go quiet unnoticed | 0 | 0 | Pass | no daily meters in this scenario |
| C-45 Marketplace metering records accepted | 40 | 0 | Pass | 40 daily record(s) sent; 0 rejection(s) flagged, 0 not yet accepted |
| C-46 Launch readiness before anything new bills | 0 | 0 | Pass | no new capabilities in this scenario |
| C-47 Unit conversion and rounding | 0 | 0 | Pass | no usage needed converting |
| C-48 Pre-bill review of usage invoices | 4 | 0 | Pass | review not switched on; 4 usage invoice(s) still tested against the contract price |
| C-49 Billing accuracy monitoring | 0 | 0 | Pass | 1 closed month(s), no credits for billing errors |

## Trial balance and balances at 2026-08-05

Total debits 1388.00 = total credits 1388.00: ties.

| Account | Balance |
|---|---|
| Cash | 1362.48 |
| UsageRevenue | 1388.00 |
| MarketplaceFees | 25.52 |

## Aging at 2026-08-05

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
| 2026-07-01 | note |  |  | K1: marketplace-billed, end-customer credit limit not applied |
