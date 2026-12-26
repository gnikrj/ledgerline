# S16 - Write-off rejected for segregation of duties, then a valid write-off

Result: **PASS**. Replayed through 2026-06-30.

Ironbark Supply owes 4000.00 on K1-L1-2026-01, about four months past due. It is fully reserved on 2026-06-01 (BadDebtExpense 4000.00, AllowanceForCreditLoss 4000.00). The first write-off attempt on 2026-06-15 is posted and approved by the same person (J. Reyes). It is rejected and logged as control C-09 exception (control_exceptions C-09 = 1). AR stays 4000.00 and the allowance stays 4000.00 on 06-15. On 2026-06-16 a different approver (M. Okafor) approves the write-off posted by A. Patel: AR = 4000.00 - 4000.00 = 0.00 and allowance = 4000.00 - 4000.00 = 0.00 at 2026-06-30. BadDebtExpense remains 4000.00. Why it matters: the person who posts a write-off must not approve it. Otherwise one person can clear a receivable and hide a theft.

## Expected checks (6 of 6 passed)

| Check | Expected | Actual | Status |
|---|---|---|---|
| C-09 exceptions | 1 | 1 | Pass |
| AccountsReceivable at 2026-06-15 | 4000.00 | 4000.00 | Pass |
| AllowanceForCreditLoss at 2026-06-15 | 4000.00 | 4000.00 | Pass |
| AccountsReceivable at 2026-06-30 | 0.00 | 0.00 | Pass |
| AllowanceForCreditLoss at 2026-06-30 | 0.00 | 0.00 | Pass |
| BadDebtExpense at 2026-06-30 | 4000.00 | 4000.00 | Pass |

## Controls

| Control | Population | Exceptions caught | Result | Note |
|---|---|---|---|---|
| C-01 Credit check before activation | 1 | 0 | Pass | all contracts were within credit limit at signature |
| C-02 Invoices only from schedule or closed usage | 1 | 0 | Pass | every invoice traces to a schedule line or a closed usage period (also enforced by the compiler) |
| C-03 Every journal entry balances | 9 | 0 | Pass | debits equal credits on every posted entry |
| C-04 Usage deduplicated by event_id | 0 | 0 | Pass | no duplicate event_ids |
| C-05 Bank lines deduplicated; payment applied once | 0 | 0 | Pass | no duplicate bank lines |
| C-06 Usage rating recomputed | 0 | 0 | Pass | each usage and commit invoice recomputed from contract pricing |
| C-07 Usage cutoff | 0 | 0 | Pass | no usage arrived after its period closed |
| C-08 Roll-forwards tie to the GL | 18 | 0 | Pass | beginning + additions - releases = ending, and ending = GL, for DeferredRevenue, UnbilledReceivable and AR |
| C-09 Write-off segregation of duties | 2 | 1 | Pass | 1 same-person write-off(s) rejected; 1 valid write-off(s) posted |
| C-10 Report completeness and accuracy (IPE) | 4 | 0 | Pass | aging, deductions, unapplied cash and invoice register each agree to the GL |
| C-11 Ratable schedules sum to contract value | 1 | 0 | Pass | cumulative method: schedules never exceed, and finish exactly at, the allocated price |
| C-12 Trial balance ties at period end | 6 | 0 | Pass | total debits equal total credits at every period end |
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
| C-49 Billing accuracy monitoring | 0 | 0 | Pass | 6 closed month(s), no credits for billing errors |

## Trial balance and balances at 2026-06-30

Total debits 4000.00 = total credits 4000.00: ties.

| Account | Balance |
|---|---|
| DeferredRevenue | 2060.27 |
| SubscriptionRevenue | 1939.73 |
| BadDebtExpense | 4000.00 |

## Aging at 2026-06-30

| Bucket | Amount |
|---|---|
| Current | 0.00 |
| 1-30 | 0.00 |
| 31-60 | 0.00 |
| 61-90 | 0.00 |
| 90+ | 0.00 |

## Exceptions caught, flags and notes

| Date | Kind | Control | Reference | Detail |
|---|---|---|---|---|
| 2026-06-15 | control exception caught | C-09 | K1-L1-2026-01 | write-off of 4000.00 rejected: segregation of duties: J. Reyes both posted and approved the write-off |
