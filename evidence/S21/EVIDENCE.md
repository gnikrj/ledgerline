# S21 - Trial credits run out mid-month; pay-as-you-go card picks up the rest

Result: **PASS**. Replayed through 2026-05-01.

A self-serve sign-up on the Scale plan gets 300.00 of trial credits for 30 days (2026-03-10 to 2026-04-08) and has a card on file. Usage: 2,000 compute-unit-minutes and 500 GB of storage every day. March (22 days): compute 44,000 x 0.0055 = 242.00; storage 11,000 GB-days / 31 x 0.024 = 8.52. Both are covered by trial credits, so the March invoices are zero and are not issued; 49.48 of credit is left. The trial expires on 2026-04-08, so the engine cuts April there: usage 2026-04-01 to 04-08 is segment S1. Compute 16,000 x 0.0055 = 88.00, less the last 49.48 of credit = 38.52; storage 4,000 / 30 x 0.024 = 3.20. Both are invoiced 2026-04-09 and charged to the card that day. The rest of April (22 days) bills at month end: compute 44,000 x 0.0055 = 242.00; storage 11,000 / 30 x 0.024 = 8.80. Usage revenue is only what was billed: 38.52 + 3.20 + 242.00 + 8.80 = 292.52. Trial credits post nothing (no revenue for the 300.00 of usage they covered, no breakage when they lapse). Why it matters: free trial usage is not revenue, and the trial must stop covering usage on its expiry date, not at month end.

## Expected checks (10 of 10 passed)

| Check | Expected | Actual | Status |
|---|---|---|---|
| UsageRevenue at 2026-03-31 | 0.00 | 0.00 | Pass |
| invoice K1-L2-2026-04-S1 total | 38.52 | 38.52 | Pass |
| invoice K1-L3-2026-04-S1 total | 3.20 | 3.20 | Pass |
| invoice K1-L2-2026-04 total | 242.00 | 242.00 | Pass |
| invoice K1-L3-2026-04 total | 8.80 | 8.80 | Pass |
| UsageRevenue at 2026-05-01 | 292.52 | 292.52 | Pass |
| BreakageRevenue at 2026-05-01 | 0.00 | 0.00 | Pass |
| Cash at 2026-05-01 | 292.52 | 292.52 | Pass |
| AccountsReceivable at 2026-05-01 | 0.00 | 0.00 | Pass |
| C-39 exceptions | 0 | 0 | Pass |

## Controls

| Control | Population | Exceptions caught | Result | Note |
|---|---|---|---|---|
| C-01 Credit check before activation | 1 | 0 | Pass | all contracts were within credit limit at signature |
| C-02 Invoices only from schedule or closed usage | 4 | 0 | Pass | every invoice traces to a schedule line or a closed usage period (also enforced by the compiler) |
| C-03 Every journal entry balances | 16 | 0 | Pass | debits equal credits on every posted entry |
| C-04 Usage deduplicated by event_id | 104 | 0 | Pass | no duplicate event_ids |
| C-05 Bank lines deduplicated; payment applied once | 4 | 0 | Pass | no duplicate bank lines |
| C-06 Usage rating recomputed | 6 | 0 | Pass | each usage and commit invoice recomputed from contract pricing |
| C-07 Usage cutoff | 104 | 0 | Pass | no usage arrived after its period closed |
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
| C-39 Trial credits: no invoice, revenue or breakage | 1 | 0 | Pass | 1 trial credit pool(s): never invoiced, no revenue on covered usage, no breakage |
| C-40 Card dunning within the grace period | 0 | 0 | Pass | no failed card charges |
| C-41 Plan changes are prospective | 0 | 0 | Pass | no plan changes |
| C-42 Metering completeness, product to invoice | 104 | 0 | Pass | 104 reading(s) received, each in one place; 0 product total(s) compared, 0 difference(s) flagged, 0 still open |
| C-43 Unbillable usage held, never dropped | 104 | 0 | Pass | every reading had a contract and a price |
| C-44 Daily meters never go quiet unnoticed | 0 | 0 | Pass | no daily meters in this scenario |
| C-45 Marketplace metering records accepted | 0 | 0 | Pass | no usage sent to a marketplace |
| C-46 Launch readiness before anything new bills | 0 | 0 | Pass | no new capabilities in this scenario |
| C-47 Unit conversion and rounding | 0 | 0 | Pass | no usage needed converting |
| C-48 Pre-bill review of usage invoices | 4 | 0 | Pass | review not switched on; 4 usage invoice(s) still tested against the contract price |
| C-49 Billing accuracy monitoring | 0 | 0 | Pass | 2 closed month(s), no credits for billing errors |

## Trial balance and balances at 2026-05-01

Total debits 292.52 = total credits 292.52: ties.

| Account | Balance |
|---|---|
| Cash | 292.52 |
| UsageRevenue | 292.52 |

## Aging at 2026-05-01

| Bucket | Amount |
|---|---|
| Current | 0.00 |
| 1-30 | 0.00 |
| 31-60 | 0.00 |
| 61-90 | 0.00 |
| 90+ | 0.00 |

DSO (AR / trailing 90-day billings x 90): 0 days.
