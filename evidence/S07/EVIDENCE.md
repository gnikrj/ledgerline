# S07 - Duplicate usage events in the metering feed

Result: **PASS**. Replayed through 2026-01-31.

The metering feed resends two event_ids: UE-1002 and UE-1001 each arrive twice (two duplicates in total). Each event_id must count once. Unique usage: 50000 + 30000 + 20000 = 100000 transactions x 0.02 = 2000.00, which is invoice K1-L1-2026-01 at the January close. Expected: the engine ignores the 2 duplicate events and records them as control C-04 exceptions (control_exceptions C-04 = 2). Why it matters: double-counted usage overbills the customer and overstates usage revenue. The event_id is the dedupe key, so a feed replay must not change the invoice.

## Expected checks (3 of 3 passed)

| Check | Expected | Actual | Status |
|---|---|---|---|
| invoice K1-L1-2026-01 total | 2000.00 | 2000.00 | Pass |
| AccountsReceivable at 2026-01-31 | 2000.00 | 2000.00 | Pass |
| C-04 exceptions | 2 | 2 | Pass |

## Controls

| Control | Population | Exceptions caught | Result | Note |
|---|---|---|---|---|
| C-01 Credit check before activation | 1 | 0 | Pass | all contracts were within credit limit at signature |
| C-02 Invoices only from schedule or closed usage | 1 | 0 | Pass | every invoice traces to a schedule line or a closed usage period (also enforced by the compiler) |
| C-03 Every journal entry balances | 2 | 0 | Pass | debits equal credits on every posted entry |
| C-04 Usage deduplicated by event_id | 5 | 2 | Pass | 2 duplicate event_id(s) ignored |
| C-05 Bank lines deduplicated; payment applied once | 0 | 0 | Pass | no duplicate bank lines |
| C-06 Usage rating recomputed | 1 | 0 | Pass | each usage and commit invoice recomputed from contract pricing |
| C-07 Usage cutoff | 3 | 0 | Pass | no usage arrived after its period closed |
| C-08 Roll-forwards tie to the GL | 3 | 0 | Pass | beginning + additions - releases = ending, and ending = GL, for DeferredRevenue, UnbilledReceivable and AR |
| C-09 Write-off segregation of duties | 0 | 0 | Pass | 0 same-person write-off(s) rejected; 0 valid write-off(s) posted |
| C-10 Report completeness and accuracy (IPE) | 4 | 0 | Pass | aging, deductions, unapplied cash and invoice register each agree to the GL |
| C-11 Ratable schedules sum to contract value | 0 | 0 | Pass | cumulative method: schedules never exceed, and finish exactly at, the allocated price |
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
| C-42 Metering completeness, product to invoice | 5 | 0 | Pass | 5 reading(s) received, each in one place; 0 product total(s) compared, 0 difference(s) flagged, 0 still open |
| C-43 Unbillable usage held, never dropped | 5 | 0 | Pass | every reading had a contract and a price |
| C-44 Daily meters never go quiet unnoticed | 0 | 0 | Pass | no daily meters in this scenario |
| C-45 Marketplace metering records accepted | 0 | 0 | Pass | no usage sent to a marketplace |
| C-46 Launch readiness before anything new bills | 0 | 0 | Pass | no new capabilities in this scenario |
| C-47 Unit conversion and rounding | 0 | 0 | Pass | no usage needed converting |
| C-48 Pre-bill review of usage invoices | 1 | 0 | Pass | review not switched on; 1 usage invoice(s) still tested against the contract price |
| C-49 Billing accuracy monitoring | 0 | 0 | Pass | 1 closed month(s), no credits for billing errors |

## Trial balance and balances at 2026-01-31

Total debits 2000.00 = total credits 2000.00: ties.

| Account | Balance |
|---|---|
| AccountsReceivable | 2000.00 |
| UsageRevenue | 2000.00 |

## Aging at 2026-01-31

| Bucket | Amount |
|---|---|
| Current | 2000.00 |
| 1-30 | 0.00 |
| 31-60 | 0.00 |
| 61-90 | 0.00 |
| 90+ | 0.00 |

DSO (AR / trailing 90-day billings x 90): 90 days.

## Exceptions caught, flags and notes

| Date | Kind | Control | Reference | Detail |
|---|---|---|---|---|
| 2026-01-16 | control exception caught | C-04 | UE-1002 | duplicate usage event_id ignored |
| 2026-01-28 | control exception caught | C-04 | UE-1001 | duplicate usage event_id ignored |
