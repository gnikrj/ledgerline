# S28 - Metering: from the product's readings to the invoice

Result: **PASS**. Replayed through 2026-05-05.

Raw readings from three product services. Compute on K1: svc-a 30 days x 10,000 = 300,000 (one day arrives in two parts) plus svc-c 21 days x 5,000 = 105,000, held until the service is registered on Apr 21; 405,000 x 0.0055 = 2,227.50. Storage: 30 readings of 1,000 GB / 30 days x 0.024 = 24.00, including two days backfilled. Compute on K2 through AWS: 600,000 x 0.0055 = 3,300.00, fee 3% = 99.00. AR and usage revenue = 2,227.50 + 24.00 + 3,300.00 = 5,551.50. Caught on the way: a replayed reading (C-04), a day short by 4,000 against the product's own total (C-42), a service with no contract and a new meter with no price (C-43), storage quiet for two days (C-44), two rejected marketplace records (C-45), and usage that arrived after April closed (C-07).

## Expected checks (12 of 12 passed)

| Check | Expected | Actual | Status |
|---|---|---|---|
| invoice K1-L1-2026-04 total | 2227.50 | 2227.50 | Pass |
| invoice K1-L2-2026-04 total | 24.00 | 24.00 | Pass |
| invoice K2-L1-2026-04 total | 3300.00 | 3300.00 | Pass |
| AccountsReceivable at 2026-05-05 | 5551.50 | 5551.50 | Pass |
| UsageRevenue at 2026-05-05 | 5551.50 | 5551.50 | Pass |
| MarketplaceFees at 2026-05-05 | 99.00 | 99.00 | Pass |
| C-04 exceptions | 1 | 1 | Pass |
| C-07 exceptions | 1 | 1 | Pass |
| C-42 exceptions | 1 | 1 | Pass |
| C-43 exceptions | 2 | 2 | Pass |
| C-44 exceptions | 1 | 1 | Pass |
| C-45 exceptions | 2 | 2 | Pass |

## Controls

| Control | Population | Exceptions caught | Result | Note |
|---|---|---|---|---|
| C-01 Credit check before activation | 2 | 0 | Pass | all contracts were within credit limit at signature |
| C-02 Invoices only from schedule or closed usage | 3 | 0 | Pass | every invoice traces to a schedule line or a closed usage period (also enforced by the compiler) |
| C-03 Every journal entry balances | 7 | 0 | Pass | debits equal credits on every posted entry |
| C-04 Usage deduplicated by event_id | 120 | 1 | Pass | 1 duplicate event_id(s) ignored |
| C-05 Bank lines deduplicated; payment applied once | 0 | 0 | Pass | no duplicate bank lines |
| C-06 Usage rating recomputed | 3 | 0 | Pass | each usage and commit invoice recomputed from contract pricing |
| C-07 Usage cutoff | 118 | 1 | Pass | 1 late usage event(s) flagged and booked to the next open period |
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
| C-42 Metering completeness, product to invoice | 120 | 1 | Pass | 120 reading(s) received, each in one place; 2 product total(s) compared, 1 difference(s) flagged, 0 still open |
| C-43 Unbillable usage held, never dropped | 120 | 2 | Pass | 2 service meter(s) held for a missing contract or price; 1 reading(s) still held |
| C-44 Daily meters never go quiet unnoticed | 35 | 1 | Pass | 35 meter-day(s) checked; 1 quiet spell(s) flagged, 0 not backfilled |
| C-45 Marketplace metering records accepted | 30 | 2 | Pass | 30 daily record(s) sent; 2 rejection(s) flagged, 1 not yet accepted |
| C-46 Launch readiness before anything new bills | 0 | 0 | Pass | no new capabilities in this scenario |
| C-47 Unit conversion and rounding | 0 | 0 | Pass | no usage needed converting |
| C-48 Pre-bill review of usage invoices | 3 | 0 | Pass | review not switched on; 3 usage invoice(s) still tested against the contract price |
| C-49 Billing accuracy monitoring | 0 | 0 | Pass | 1 closed month(s), no credits for billing errors |

## Trial balance and balances at 2026-05-05

Total debits 5650.50 = total credits 5650.50: ties.

| Account | Balance |
|---|---|
| AccountsReceivable | 5551.50 |
| UsageRevenue | 5551.50 |
| MarketplaceFees | 99.00 |
| AccruedMarketplaceFees | 99.00 |

## Aging at 2026-05-05

| Bucket | Amount |
|---|---|
| Current | 5551.50 |
| 1-30 | 0.00 |
| 31-60 | 0.00 |
| 61-90 | 0.00 |
| 90+ | 0.00 |

DSO (AR / trailing 90-day billings x 90): 90 days.

## Exceptions caught, flags and notes

| Date | Kind | Control | Reference | Detail |
|---|---|---|---|---|
| 2026-04-01 | note |  |  | K2: marketplace-billed, end-customer credit limit not applied |
| 2026-04-05 | control exception caught | C-04 | a-cpu-04-05 | duplicate usage event_id ignored |
| 2026-04-10 | control exception caught | C-43 | svc-c/compute | reading held, not billed: service is not registered to a contract |
| 2026-04-13 | control exception caught | C-42 | svc-a/compute | product metered 10000 on 2026-04-12, billing received 6000: 4000 missing, worth 22.00 |
| 2026-04-18 | control exception caught | C-44 | svc-a/storage | daily meter reported nothing for 2026-04-17 |
| 2026-04-23 | control exception caught | C-45 | K2/compute_minutes | marketplace rejected the 2026-04-22 metering record of 20000, worth 110.00: customer id not recognized |
| 2026-04-25 | control exception caught | C-43 | svc-a/vector_search | reading held, not billed: meter has no price on the contract |
| 2026-04-28 | control exception caught | C-45 | K2/compute_minutes | marketplace rejected the 2026-04-27 metering record of 20000, worth 110.00: record arrived outside the submission window |
| 2026-05-03 | control exception caught | C-07 | b-cpu-04-30b | usage dated in closed period 2026-04; booked to 2026-05 |
