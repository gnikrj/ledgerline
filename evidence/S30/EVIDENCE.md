# S30 - Month-end bill run with pre-bill review

Result: **PASS**. Replayed through 2026-04-20.

Six contracts at 0.005 a unit, two clean months, then the March bill run. K1 220,000 = 1,100.00 and K2 90,000 = 450.00 pass every check and are issued Mar 31. K3 used 400,000 = 2,000.00, 3.6x its average of 110,000: a runaway job, released Apr 2. K4 moved to a new service nobody registered, so 160,000 units are held and the draft is 40,000 = 200.00 against 1,000.00 last month (-80%); once the service is registered it is rebuilt at 200,000 = 1,000.00. K5 used 280,000 = 1,400.00 with 1,000.00 of prepaid credits left; a signed top-up of 2,000.00 was missing, and with it the draft draws 1,400.00 of credits and nothing is due. K6 has a new price of 0.006 typed in and back-dated to Mar 1 with no amendment: 120,000 = 720.00 against 600.00 at the contract price. Its release is refused, the price is fixed and it is issued at 600.00. In April a 110.00 credit on K1 is our error: March is 4 of 5 invoices right first time = 80.0%, and 1 - 110.00 / 5,150.00 = 97.9% accurate. AR = usage 3,500.00 + 3,700.00 + 5,150.00, credits 3,000.00 + 2,000.00, less 110.00 = 17,240.00. Usage revenue = 3,500.00 + 3,700.00 + 5,150.00 + 3,400.00 drawn - 110.00 = 15,640.00. At Mar 31 the four held drafts leave 2,000.00 + 200.00 + 400.00 + 720.00 = 3,320.00 in unbilled.

## Expected checks (26 of 26 passed)

| Check | Expected | Actual | Status |
|---|---|---|---|
| invoice K1-L1-2026-03 total | 1100.00 | 1100.00 | Pass |
| invoice K2-L1-2026-03 total | 450.00 | 450.00 | Pass |
| invoice K3-L1-2026-03 total | 2000.00 | 2000.00 | Pass |
| invoice K4-L1-2026-03 total | 1000.00 | 1000.00 | Pass |
| invoice K6-L1-2026-03 total | 600.00 | 600.00 | Pass |
| invoice CM-K1-L1-2026-03 total | 110.00 | 110.00 | Pass |
| draft K1-L1-2026-03 status | issued clean | issued clean | Pass |
| draft K2-L1-2026-03 status | issued clean | issued clean | Pass |
| draft K3-L1-2026-03 status | released | released | Pass |
| draft K4-L1-2026-03 status | corrected | corrected | Pass |
| draft K5-L1-2026-03 status | corrected | corrected | Pass |
| draft K6-L1-2026-03 status | corrected | corrected | Pass |
| UnbilledReceivable at 2026-03-31 | 3320.00 | 3320.00 | Pass |
| UnbilledReceivable at 2026-04-20 | 0.00 | 0.00 | Pass |
| AccountsReceivable at 2026-04-20 | 17240.00 | 17240.00 | Pass |
| UsageRevenue at 2026-04-20 | 15640.00 | 15640.00 | Pass |
| DeferredRevenue at 2026-04-20 | 1600.00 | 1600.00 | Pass |
| C-48 exceptions | 5 | 5 | Pass |
| C-49 exceptions | 1 | 1 | Pass |
| C-43 exceptions | 1 | 1 | Pass |
| C-07 exceptions | 2 | 2 | Pass |
| 2026-02 first_time_right_pct | 100.0 | 100.0 | Pass |
| 2026-03 first_time_right_pct | 80.0 | 80.0 | Pass |
| 2026-03 billing_accuracy_pct | 97.9 | 97.9 | Pass |
| 2026-03 drafts_flagged_pct | 66.7 | 66.7 | Pass |
| 2026-03 avg_days_held | 2.3 | 2.3 | Pass |

## Controls

| Control | Population | Exceptions caught | Result | Note |
|---|---|---|---|---|
| C-01 Credit check before activation | 6 | 0 | Pass | all contracts were within credit limit at signature |
| C-02 Invoices only from schedule or closed usage | 17 | 0 | Pass | every invoice traces to a schedule line or a closed usage period (also enforced by the compiler) |
| C-03 Every journal entry balances | 40 | 0 | Pass | debits equal credits on every posted entry |
| C-04 Usage deduplicated by event_id | 20 | 0 | Pass | no duplicate event_ids |
| C-05 Bank lines deduplicated; payment applied once | 0 | 0 | Pass | no duplicate bank lines |
| C-06 Usage rating recomputed | 18 | 0 | Pass | each usage and commit invoice recomputed from contract pricing |
| C-07 Usage cutoff | 20 | 2 | Pass | 2 late usage event(s) flagged and booked to the next open period |
| C-08 Roll-forwards tie to the GL | 12 | 0 | Pass | beginning + additions - releases = ending, and ending = GL, for DeferredRevenue, UnbilledReceivable and AR |
| C-09 Write-off segregation of duties | 0 | 0 | Pass | 0 same-person write-off(s) rejected; 0 valid write-off(s) posted |
| C-10 Report completeness and accuracy (IPE) | 4 | 0 | Pass | aging, deductions, unapplied cash and invoice register each agree to the GL |
| C-11 Ratable schedules sum to contract value | 0 | 0 | Pass | cumulative method: schedules never exceed, and finish exactly at, the allocated price |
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
| C-42 Metering completeness, product to invoice | 20 | 0 | Pass | 20 reading(s) received, each in one place; 0 product total(s) compared, 0 difference(s) flagged, 0 still open |
| C-43 Unbillable usage held, never dropped | 20 | 1 | Pass | 1 service meter(s) held for a missing contract or price; 0 reading(s) still held |
| C-44 Daily meters never go quiet unnoticed | 0 | 0 | Pass | no daily meters in this scenario |
| C-45 Marketplace metering records accepted | 0 | 0 | Pass | no usage sent to a marketplace |
| C-46 Launch readiness before anything new bills | 0 | 0 | Pass | no new capabilities in this scenario |
| C-47 Unit conversion and rounding | 0 | 0 | Pass | no usage needed converting |
| C-48 Pre-bill review of usage invoices | 18 | 5 | Pass | 18 draft(s): 14 issued clean, 1 released, 3 corrected, 0 voided, 0 in review; thresholds 2026-12-26 |
| C-49 Billing accuracy monitoring | 1 | 1 | Pass | 1 billing error(s) credited; 2026-03 first-time-right 80.0%, accuracy 97.9% |

## Trial balance and balances at 2026-04-20

Total debits 17240.00 = total credits 17240.00: ties.

| Account | Balance |
|---|---|
| AccountsReceivable | 17240.00 |
| DeferredRevenue | 1600.00 |
| UsageRevenue | 15640.00 |

## Aging at 2026-04-20

| Bucket | Amount |
|---|---|
| Current | 7040.00 |
| 1-30 | 3700.00 |
| 31-60 | 3500.00 |
| 61-90 | 3000.00 |
| 90+ | 0.00 |

DSO (AR / trailing 90-day billings x 90): 108.1 days.

## Exceptions caught, flags and notes

| Date | Kind | Control | Reference | Detail |
|---|---|---|---|---|
| 2026-03-12 | control exception caught | C-43 | svc-new/compute | reading held, not billed: service is not registered to a contract |
| 2026-03-31 | control exception caught | C-48 | K3-L1-2026-03 | draft held for review; usage spike: usage 400000 is 3.6x the 2-period average of 110000; out of band: charges 2000.00 are +233.3% against 600.00 last time |
| 2026-03-31 | control exception caught | C-48 | K4-L1-2026-03 | draft held for review; out of band: charges 200.00 are -80.0% against 1000.00 last time |
| 2026-03-31 | control exception caught | C-48 | K5-L1-2026-03 | draft held for review; credit balance: charges 1400.00 are more than the 1000.00 of credits left |
| 2026-03-31 | control exception caught | C-48 | K6-L1-2026-03 | draft held for review; rate check: billed at 0.006 a unit; the contract says 0.005 a unit |
| 2026-04-01 | control exception caught | C-48 | K6-L1-2026-03 | release refused: hard stop, correct it instead (rate check: billed at 0.006 a unit; the contract says 0.005 a unit) |
| 2026-04-03 | control exception caught | C-07 | r-2026-03-12-b | usage dated in closed period 2026-03; booked to 2026-04 |
| 2026-04-03 | control exception caught | C-07 | r-2026-03-26-b | usage dated in closed period 2026-03; booked to 2026-04 |
| 2026-04-03 | note |  |  | 2 late reading(s) for 2026-03 (160000 units) join the corrected K4-L1-2026-03 |
| 2026-04-20 | control exception caught | C-49 | CM-K1-L1-2026-03 | billing error of 110.00 credited on K1-L1-2026-03; the draft passed every check; no check named as the one that should have caught it |
