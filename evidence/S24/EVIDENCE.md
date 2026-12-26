# S24 - Failed card charges: one collected on retry, one organization suspended

Result: **PASS**. Replayed through 2026-11-30.

Two self-serve Basic customers pay by card. October: Quarry Lane runs 5,000 unit-minutes a day (155,000 x 0.0040 = 620.00); Tidewater runs 3,000 a day (93,000 x 0.0040 = 372.00). Both October invoices are issued on 2026-11-01 and both card charges fail, which opens dunning with a 14-day grace period (to 11-15). Quarry Lane's retry on 11-06 collects 620.00. Tidewater's is never collected, so on 2026-11-16 the organization is suspended (C-40) and its usage from that day is refused (five events, 11-16 to 11-20, are skipped). Open AR at 11-30 is Tidewater's 372.00; cash is 620.00. Why it matters: a failed card is followed up on a fixed clock, and service stops if it is not fixed, so unpaid usage does not keep growing.

## Expected checks (7 of 7 passed)

| Check | Expected | Actual | Status |
|---|---|---|---|
| invoice K1-L1-2026-10 total | 620.00 | 620.00 | Pass |
| invoice K2-L1-2026-10 total | 372.00 | 372.00 | Pass |
| Cash at 2026-11-30 | 620.00 | 620.00 | Pass |
| AccountsReceivable at 2026-11-30 | 372.00 | 372.00 | Pass |
| C-40 exceptions | 1 | 1 | Pass |
| contract K1 status | active | active | Pass |
| contract K2 status | suspended | suspended | Pass |

## Controls

| Control | Population | Exceptions caught | Result | Note |
|---|---|---|---|---|
| C-01 Credit check before activation | 2 | 0 | Pass | all contracts were within credit limit at signature |
| C-02 Invoices only from schedule or closed usage | 2 | 0 | Pass | every invoice traces to a schedule line or a closed usage period (also enforced by the compiler) |
| C-03 Every journal entry balances | 6 | 0 | Pass | debits equal credits on every posted entry |
| C-04 Usage deduplicated by event_id | 107 | 0 | Pass | no duplicate event_ids |
| C-05 Bank lines deduplicated; payment applied once | 1 | 0 | Pass | no duplicate bank lines |
| C-06 Usage rating recomputed | 2 | 0 | Pass | each usage and commit invoice recomputed from contract pricing |
| C-07 Usage cutoff | 107 | 0 | Pass | no usage arrived after its period closed |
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
| C-40 Card dunning within the grace period | 2 | 1 | Pass | 2 failed charge(s): 1 collected on retry, 1 suspended after 14 days |
| C-41 Plan changes are prospective | 0 | 0 | Pass | no plan changes |
| C-42 Metering completeness, product to invoice | 112 | 0 | Pass | 112 reading(s) received, each in one place; 0 product total(s) compared, 0 difference(s) flagged, 0 still open |
| C-43 Unbillable usage held, never dropped | 112 | 0 | Pass | every reading had a contract and a price |
| C-44 Daily meters never go quiet unnoticed | 0 | 0 | Pass | no daily meters in this scenario |
| C-45 Marketplace metering records accepted | 0 | 0 | Pass | no usage sent to a marketplace |
| C-46 Launch readiness before anything new bills | 0 | 0 | Pass | no new capabilities in this scenario |
| C-47 Unit conversion and rounding | 0 | 0 | Pass | no usage needed converting |
| C-48 Pre-bill review of usage invoices | 2 | 0 | Pass | review not switched on; 2 usage invoice(s) still tested against the contract price |
| C-49 Billing accuracy monitoring | 0 | 0 | Pass | 1 closed month(s), no credits for billing errors |

## Trial balance and balances at 2026-11-30

Total debits 992.00 = total credits 992.00: ties.

| Account | Balance |
|---|---|
| Cash | 620.00 |
| AccountsReceivable | 372.00 |
| UsageRevenue | 992.00 |

## Aging at 2026-11-30

| Bucket | Amount |
|---|---|
| Current | 0.00 |
| 1-30 | 372.00 |
| 31-60 | 0.00 |
| 61-90 | 0.00 |
| 90+ | 0.00 |

DSO (AR / trailing 90-day billings x 90): 33.8 days.

## Exceptions caught, flags and notes

| Date | Kind | Control | Reference | Detail |
|---|---|---|---|---|
| 2026-11-16 | control exception caught | C-40 | K2-L1-2026-10 | charge failed 2026-11-01, not collected within 14 days; C2 suspended |
| 2026-11-16 | note |  |  | usage K2-cpu-2026-11-16 skipped: C2 is suspended for non-payment |
| 2026-11-17 | note |  |  | usage K2-cpu-2026-11-17 skipped: C2 is suspended for non-payment |
| 2026-11-18 | note |  |  | usage K2-cpu-2026-11-18 skipped: C2 is suspended for non-payment |
| 2026-11-19 | note |  |  | usage K2-cpu-2026-11-19 skipped: C2 is suspended for non-payment |
| 2026-11-20 | note |  |  | usage K2-cpu-2026-11-20 skipped: C2 is suspended for non-payment |
