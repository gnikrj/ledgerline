# S29 - Launch: a new AI capability from request to first invoice

Result: **PASS**. Replayed through 2026-03-31.

An AI query assistant is metered in seconds and billed in minutes at 0.20 credits (one credit is 1.00). Requested Mar 1; readings start Mar 5 and are held because it isn't live (C-46). The first rating rounds every reading up: the test of 3 x 90 s = 270 s = 4.5 min should bill 5 minutes for 1.00 and bills 2 + 2 + 2 = 6 for 1.20, so go-live is refused on Mar 10 (C-46). The rating is changed to round the invoice total, the tests pass, revenue signs off Mar 12 and it goes live Mar 14. The 9 held days are released with their own dates. March: 27 days x 1,810 s = 48,870 s / 60 = 814.5 min, billed as 815 x 0.20 = 163.00. Residual 0.5 min = 0.10, inside the limit of 1 (C-47). Rounding each reading up would have billed 27 x 31 = 837 min = 167.40. Compute on the same contract: 100,000 x 0.0055 = 550.00. AR and usage revenue = 163.00 + 550.00 = 713.00. Requested Mar 1, first invoice Mar 31: 30 days to monetize. Illustrative cost 815 x 0.08 = 65.20, margin 97.80.

## Expected checks (16 of 16 passed)

| Check | Expected | Actual | Status |
|---|---|---|---|
| invoice K1-L2-2026-03 total | 163.00 | 163.00 | Pass |
| invoice K1-L1-2026-03 total | 550.00 | 550.00 | Pass |
| AccountsReceivable at 2026-03-31 | 713.00 | 713.00 | Pass |
| UsageRevenue at 2026-03-31 | 713.00 | 713.00 | Pass |
| UnbilledReceivable at 2026-03-31 | 0.00 | 0.00 | Pass |
| C-46 exceptions | 2 | 2 | Pass |
| C-47 exceptions | 0 | 0 | Pass |
| C-43 exceptions | 0 | 0 | Pass |
| C-48 exceptions | 0 | 0 | Pass |
| AI query assistant state | live | live | Pass |
| AI query assistant live_on | 2026-03-14 | 2026-03-14 | Pass |
| AI query assistant tests_passed | 2 | 2 | Pass |
| AI query assistant held_quantity | 0 | 0 | Pass |
| AI query assistant time_to_monetize_days | 30 | 30 | Pass |
| AI query assistant illustrative_margin | 97.80 | 97.80 | Pass |
| 2026-03 metering_reliability_pct | 100.0 | 100.0 | Pass |

## Controls

| Control | Population | Exceptions caught | Result | Note |
|---|---|---|---|---|
| C-01 Credit check before activation | 1 | 0 | Pass | all contracts were within credit limit at signature |
| C-02 Invoices only from schedule or closed usage | 2 | 0 | Pass | every invoice traces to a schedule line or a closed usage period (also enforced by the compiler) |
| C-03 Every journal entry balances | 4 | 0 | Pass | debits equal credits on every posted entry |
| C-04 Usage deduplicated by event_id | 28 | 0 | Pass | no duplicate event_ids |
| C-05 Bank lines deduplicated; payment applied once | 0 | 0 | Pass | no duplicate bank lines |
| C-06 Usage rating recomputed | 2 | 0 | Pass | each usage and commit invoice recomputed from contract pricing |
| C-07 Usage cutoff | 28 | 0 | Pass | no usage arrived after its period closed |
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
| C-42 Metering completeness, product to invoice | 28 | 0 | Pass | 28 reading(s) received, each in one place; 0 product total(s) compared, 0 difference(s) flagged, 0 still open |
| C-43 Unbillable usage held, never dropped | 28 | 0 | Pass | every reading had a contract and a price |
| C-44 Daily meters never go quiet unnoticed | 0 | 0 | Pass | no daily meters in this scenario |
| C-45 Marketplace metering records accepted | 0 | 0 | Pass | no usage sent to a marketplace |
| C-46 Launch readiness before anything new bills | 1 | 2 | Pass | 1 capability launch(es), 1 live; 2 early reading group(s), go-live(s) or price change(s) stopped; 0 reading(s) still held |
| C-47 Unit conversion and rounding | 1 | 0 | Pass | 1 invoice(s) converted; rounding moved 0.5 units in total; 0 over the limit of 1 |
| C-48 Pre-bill review of usage invoices | 2 | 0 | Pass | 2 draft(s): 2 issued clean, 0 released, 0 corrected, 0 voided, 0 in review; thresholds 2026-12-26 |
| C-49 Billing accuracy monitoring | 0 | 0 | Pass | 1 closed month(s), no credits for billing errors |

## Trial balance and balances at 2026-03-31

Total debits 713.00 = total credits 713.00: ties.

| Account | Balance |
|---|---|
| AccountsReceivable | 713.00 |
| UsageRevenue | 713.00 |

## Aging at 2026-03-31

| Bucket | Amount |
|---|---|
| Current | 713.00 |
| 1-30 | 0.00 |
| 31-60 | 0.00 |
| 61-90 | 0.00 |
| 90+ | 0.00 |

DSO (AR / trailing 90-day billings x 90): 90 days.

## Exceptions caught, flags and notes

| Date | Kind | Control | Reference | Detail |
|---|---|---|---|---|
| 2026-03-05 | control exception caught | C-46 | svc-a/assistant | reading held, not billed: capability is not live yet |
| 2026-03-10 | control exception caught | C-46 | AI query assistant | go-live refused: test T1 bills 6 for 1.20, expected 5 for 1.00; no revenue sign-off |
