# S15 - Subscription plus implementation services bundle with SSP reallocation

Result: **PASS**. Replayed through 2026-03-31.

One contract, two fixed-fee lines, each with a standalone selling price (SSP). Billing: subscription 90000.00 annual in advance (K1-L1-2026-01) and services 30000.00 invoiced at start (K1-L2-2026-01). Fixed consideration = 120000.00. SSP total = 80000.00 + 20000.00 = 100000.00. Allocated revenue: subscription = 120000.00 x 80000 / 100000 = 96000.00; services = 120000.00 x 20000 / 100000 = 24000.00. Subscription revenue to 2026-03-31 = 96000.00 x 90 / 365 = 23671.23. Services revenue = 24000.00, recognized when services_complete fires on 2026-02-27. Billing does not change, only allocation does. The gap between billed and allocated amounts (6000.00 on each line) nets to zero over the term; v1 tracks contract assets and liabilities gross, so this scenario asserts only the revenue lines. Why it matters: ASC 606 allocates by relative SSP, so revenue timing follows SSP and not the invoice amounts.

## Expected checks (4 of 4 passed)

| Check | Expected | Actual | Status |
|---|---|---|---|
| invoice K1-L1-2026-01 total | 90000.00 | 90000.00 | Pass |
| invoice K1-L2-2026-01 total | 30000.00 | 30000.00 | Pass |
| ServicesRevenue at 2026-03-31 | 24000.00 | 24000.00 | Pass |
| SubscriptionRevenue at 2026-03-31 | 23671.23 | 23671.23 | Pass |

## Controls

| Control | Population | Exceptions caught | Result | Note |
|---|---|---|---|---|
| C-01 Credit check before activation | 1 | 0 | Pass | all contracts were within credit limit at signature |
| C-02 Invoices only from schedule or closed usage | 2 | 0 | Pass | every invoice traces to a schedule line or a closed usage period (also enforced by the compiler) |
| C-03 Every journal entry balances | 6 | 0 | Pass | debits equal credits on every posted entry |
| C-04 Usage deduplicated by event_id | 0 | 0 | Pass | no duplicate event_ids |
| C-05 Bank lines deduplicated; payment applied once | 0 | 0 | Pass | no duplicate bank lines |
| C-06 Usage rating recomputed | 0 | 0 | Pass | each usage and commit invoice recomputed from contract pricing |
| C-07 Usage cutoff | 0 | 0 | Pass | no usage arrived after its period closed |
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
| C-42 Metering completeness, product to invoice | 0 | 0 | Pass | no usage metered |
| C-43 Unbillable usage held, never dropped | 0 | 0 | Pass | every reading had a contract and a price |
| C-44 Daily meters never go quiet unnoticed | 0 | 0 | Pass | no daily meters in this scenario |
| C-45 Marketplace metering records accepted | 0 | 0 | Pass | no usage sent to a marketplace |
| C-46 Launch readiness before anything new bills | 0 | 0 | Pass | no new capabilities in this scenario |
| C-47 Unit conversion and rounding | 0 | 0 | Pass | no usage needed converting |
| C-48 Pre-bill review of usage invoices | 0 | 0 | Pass | review not switched on; 0 usage invoice(s) still tested against the contract price |
| C-49 Billing accuracy monitoring | 0 | 0 | Pass | 3 closed month(s), no credits for billing errors |

## Trial balance and balances at 2026-03-31

Total debits 120000.00 = total credits 120000.00: ties.

| Account | Balance |
|---|---|
| AccountsReceivable | 120000.00 |
| DeferredRevenue | 72328.77 |
| SubscriptionRevenue | 23671.23 |
| ServicesRevenue | 24000.00 |

## Aging at 2026-03-31

| Bucket | Amount |
|---|---|
| Current | 0.00 |
| 1-30 | 0.00 |
| 31-60 | 120000.00 |
| 61-90 | 0.00 |
| 90+ | 0.00 |

DSO (AR / trailing 90-day billings x 90): 90 days.
