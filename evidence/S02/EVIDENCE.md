# S02 - Monthly-in-advance subscription, paid on time

Result: **PASS**. Replayed through 2026-04-15.

A six-month subscription billed monthly in advance and paid before each due date (net 30). Term 2026-01-01 to 2026-06-30 = 181 days inclusive. Monthly invoice = 60000.00 / 6 = 10000.00, dated the 1st of each service month. Revenue is still ratable over the whole term, not per invoice: revenue to 2026-03-31 = 60000.00 x 90 / 181 = 29834.25 (90 days). Billed to date = 3 x 10000.00 = 30000.00, so DeferredRevenue = 30000.00 - 29834.25 = 165.75. The April invoice (2026-04-01, 10000.00) is not yet due at 2026-04-15, so AR = 10000.00. Why it matters: changing the billing frequency must not change the revenue pattern; the deferred balance is billed-to-date less recognized.

## Expected checks (8 of 8 passed)

| Check | Expected | Actual | Status |
|---|---|---|---|
| invoice K1-L1-2026-01 total | 10000.00 | 10000.00 | Pass |
| invoice K1-L1-2026-02 total | 10000.00 | 10000.00 | Pass |
| invoice K1-L1-2026-03 total | 10000.00 | 10000.00 | Pass |
| invoice K1-L1-2026-04 total | 10000.00 | 10000.00 | Pass |
| SubscriptionRevenue at 2026-03-31 | 29834.25 | 29834.25 | Pass |
| DeferredRevenue at 2026-03-31 | 165.75 | 165.75 | Pass |
| AccountsReceivable at 2026-04-15 | 10000.00 | 10000.00 | Pass |
| contract K1 status | active | active | Pass |

## Controls

| Control | Population | Exceptions caught | Result | Note |
|---|---|---|---|---|
| C-01 Credit check before activation | 1 | 0 | Pass | all contracts were within credit limit at signature |
| C-02 Invoices only from schedule or closed usage | 4 | 0 | Pass | every invoice traces to a schedule line or a closed usage period (also enforced by the compiler) |
| C-03 Every journal entry balances | 13 | 0 | Pass | debits equal credits on every posted entry |
| C-04 Usage deduplicated by event_id | 0 | 0 | Pass | no duplicate event_ids |
| C-05 Bank lines deduplicated; payment applied once | 3 | 0 | Pass | no duplicate bank lines |
| C-06 Usage rating recomputed | 0 | 0 | Pass | each usage and commit invoice recomputed from contract pricing |
| C-07 Usage cutoff | 0 | 0 | Pass | no usage arrived after its period closed |
| C-08 Roll-forwards tie to the GL | 12 | 0 | Pass | beginning + additions - releases = ending, and ending = GL, for DeferredRevenue, UnbilledReceivable and AR |
| C-09 Write-off segregation of duties | 0 | 0 | Pass | 0 same-person write-off(s) rejected; 0 valid write-off(s) posted |
| C-10 Report completeness and accuracy (IPE) | 4 | 0 | Pass | aging, deductions, unapplied cash and invoice register each agree to the GL |
| C-11 Ratable schedules sum to contract value | 1 | 0 | Pass | cumulative method: schedules never exceed, and finish exactly at, the allocated price |
| C-12 Trial balance ties at period end | 4 | 0 | Pass | total debits equal total credits at every period end |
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
| C-42 Metering completeness, product to invoice | 0 | 0 | Pass | no usage metered |
| C-43 Unbillable usage held, never dropped | 0 | 0 | Pass | every reading had a contract and a price |
| C-44 Daily meters never go quiet unnoticed | 0 | 0 | Pass | no daily meters in this scenario |
| C-45 Marketplace metering records accepted | 0 | 0 | Pass | no usage sent to a marketplace |
| C-46 Launch readiness before anything new bills | 0 | 0 | Pass | no new capabilities in this scenario |
| C-47 Unit conversion and rounding | 0 | 0 | Pass | no usage needed converting |
| C-48 Pre-bill review of usage invoices | 0 | 0 | Pass | review not switched on; 0 usage invoice(s) still tested against the contract price |
| C-49 Billing accuracy monitoring | 0 | 0 | Pass | 3 closed month(s), no credits for billing errors |

## Trial balance and balances at 2026-04-15

Total debits 40000.00 = total credits 40000.00: ties.

| Account | Balance |
|---|---|
| Cash | 30000.00 |
| AccountsReceivable | 10000.00 |
| DeferredRevenue | 10165.75 |
| SubscriptionRevenue | 29834.25 |

## Aging at 2026-04-15

| Bucket | Amount |
|---|---|
| Current | 10000.00 |
| 1-30 | 0.00 |
| 31-60 | 0.00 |
| 61-90 | 0.00 |
| 90+ | 0.00 |

DSO (AR / trailing 90-day billings x 90): 30.0 days.
