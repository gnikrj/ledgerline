# Ledgerline evidence pack

All data is synthetic and the accounting policies are illustrative. This pack is the output of one command: `ledgerline run`. It is regenerated from the scenario files, so the same inputs always give the same pack.

## Result: **PASS**

- Scenarios replayed: 28 (0 failed). Basis: each scenario replayed through its own as_of date.
- Expected checks passed: 179 of 179.
- Control tests passed: 728 of 728. A control that correctly caught a potential defect counts as a pass; 21 potential defects were caught across the run.
- Trial balance (C-12): debits equal credits at every period end in 28 of 28 scenarios.
- AI policy: controls/ai_policy.json (version 2026-12-01), SHA-256 `a76189ddb50e5a89fc3b0124ec4e44d428dd5f291f04b207caec8bdfe73be66b`.

## Scenarios

| ID | Scenario | Checks | Controls | Trial balance | Result |
|---|---|---|---|---|---|
| S01 | Annual prepaid subscription starting mid-month | 6/6 | 26/26 | ties | PASS |
| S02 | Monthly-in-advance subscription, paid on time | 8/8 | 26/26 | ties | PASS |
| S03 | Usage in arrears with tiered (graduated) pricing | 5/5 | 26/26 | ties | PASS |
| S04 | Monthly minimum commit with overage in one month and shortfall in the next | 4/4 | 26/26 | ties | PASS |
| S05 | Prepaid credits drawn down by usage, with the unused balance expiring | 4/4 | 26/26 | ties | PASS |
| S06 | Mid-term upgrade of an annual subscription (prospective modification) | 5/5 | 26/26 | ties | PASS |
| S07 | Duplicate usage events in the metering feed | 3/3 | 26/26 | ties | PASS |
| S08 | Late usage dated in an already-closed period (cutoff) | 4/4 | 26/26 | ties | PASS |
| S09 | Short-pay with a reason, then dispute resolved as a credit | 4/4 | 26/26 | ties | PASS |
| S10 | Duplicate bank line (same payment_id twice) | 4/4 | 26/26 | ties | PASS |
| S11 | Payment with no remittance, held as unapplied cash, then matched | 5/5 | 26/26 | ties | PASS |
| S12 | Credit hold: contract exceeds credit limit, second customer passes | 4/4 | 26/26 | ties | PASS |
| S13 | DaaS data license recognized at a point in time (deliver_data) | 5/5 | 26/26 | ties | PASS |
| S14 | DaaS data access feed recognized ratably over the term | 5/5 | 26/26 | ties | PASS |
| S15 | Subscription plus implementation services bundle with SSP reallocation | 4/4 | 26/26 | ties | PASS |
| S16 | Write-off rejected for segregation of duties, then a valid write-off | 6/6 | 26/26 | ties | PASS |
| S17 | Peak-day usage pricing | 3/3 | 26/26 | ties | PASS |
| S18 | AI suggestion with high confidence and an exact tie: auto-applied | 4/4 | 26/26 | ties | PASS |
| S19 | AI suggestions that fail the gate go to human review | 4/4 | 26/26 | ties | PASS |
| S20 | Month in the life: subscription, usage, short-pay and unapplied cash across three customers | 16/16 | 26/26 | ties | PASS |
| S21 | Trial credits run out mid-month; pay-as-you-go card picks up the rest | 10/10 | 26/26 | ties | PASS |
| S22 | Plan upgrade mid-month: Basic to Scale, then a back-dated request | 12/12 | 26/26 | ties | PASS |
| S23 | Pay-as-you-go card crosses the 1,000 and 5,000 payment thresholds | 6/6 | 26/26 | ties | PASS |
| S24 | Failed card charges: one collected on retry, one organization suspended | 7/7 | 26/26 | ties | PASS |
| S25 | AWS Marketplace commit: credits first, then overage, paid net of fee | 12/12 | 26/26 | ties | PASS |
| S26 | Switch from Google Cloud Marketplace to card mid-month | 10/10 | 26/26 | ties | PASS |
| S27 | Spend alerts and committed-credit alerts (notifications only) | 7/7 | 26/26 | ties | PASS |
| S28 | Metering: from the product's readings to the invoice | 12/12 | 26/26 | ties | PASS |

## Controls tested

Nature and type come from controls/rcm.csv.

| Control | What it does | Nature / type | Items tested | Potential defects caught | Result |
|---|---|---|---|---|---|
| C-01 | Credit check before activation | Preventive / Automated | 34 | 1 | Pass (28/28 scenarios) |
| C-02 | Invoices only from schedule or closed usage | Preventive / Compile-time | 67 | 0 | Pass (28/28 scenarios) |
| C-03 | Every journal entry balances | Preventive / Compile-time | 243 | 0 | Pass (28/28 scenarios) |
| C-04 | Usage deduplicated by event_id | Preventive / Automated | 932 | 3 | Pass (28/28 scenarios) |
| C-05 | Bank lines deduplicated; payment applied once | Preventive / Automated | 36 | 1 | Pass (28/28 scenarios) |
| C-06 | Usage rating recomputed | Detective / Automated | 52 | 0 | Pass (28/28 scenarios) |
| C-07 | Usage cutoff | Detective / Automated | 928 | 2 | Pass (28/28 scenarios) |
| C-08 | Roll-forwards tie to the GL | Detective / Automated | 225 | 0 | Pass (28/28 scenarios) |
| C-09 | Write-off segregation of duties | Preventive / Automated | 2 | 1 | Pass (28/28 scenarios) |
| C-10 | Report completeness and accuracy (IPE) | Detective / Automated | 112 | 0 | Pass (28/28 scenarios) |
| C-11 | Ratable schedules sum to contract value | Preventive / Automated | 17 | 0 | Pass (28/28 scenarios) |
| C-12 | Trial balance ties at period end | Detective / Automated | 75 | 0 | Pass (28/28 scenarios) |
| C-13 | AI auto-apply gate | Preventive / Automated | 3 | 2 | Pass (28/28 scenarios) |
| C-14 | AI audit trail | Detective / Automated | 3 | 0 | Pass (28/28 scenarios) |
| C-15 | AI policy change management | Preventive / IT-dependent manual | 28 | 0 | Pass (28/28 scenarios) |
| C-16 | AI accuracy monitoring | Detective / IT-dependent manual | 1 | 0 | Pass (28/28 scenarios) |
| C-17 | AI policy segregation of duties | Preventive / Automated | 2 | 0 | Pass (28/28 scenarios) |

C-02 and C-03 are also enforced by the compiler; see tests/compile_fail. C-01 is enforced by the `Contract<Draft>` to `Contract<Active>` type change, and C-05 by taking `Payment` by value.

## Exceptions the controls caught

| Scenario | Control | Date | Reference | What happened |
|---|---|---|---|---|
| S07 | C-04 | 2026-01-16 | UE-1002 | duplicate usage event_id ignored |
| S07 | C-04 | 2026-01-28 | UE-1001 | duplicate usage event_id ignored |
| S08 | C-07 | 2026-01-31 | UE-8002 | usage dated in closed period 2026-01; booked to 2026-02 |
| S10 | C-05 | 2026-02-06 | P-7741 | duplicate bank line: payment_id P-7741 was already received |
| S12 | C-01 | 2026-01-05 | K1 | credit hold: exposure 25000.00 exceeds limit 20000.00 |
| S16 | C-09 | 2026-06-15 | K1-L1-2026-01 | write-off of 4000.00 rejected: segregation of duties: J. Reyes both posted and approved the write-off |
| S19 | C-13 | 2026-02-03 | P-4001->K1-L1-2026-01 | routed to review: confidence 0.72 below minimum 0.90 |
| S19 | C-13 | 2026-02-04 | P-4002->K2-L1-2026-01 | routed to review: amount 72000.00 above auto-apply limit 50000.00 |
| S22 | C-41 | 2026-07-10 | K1-L1 | plan change to Enterprise requested back-dated to 2026-07-01; applied prospectively from 2026-07-10 |
| S24 | C-40 | 2026-11-16 | K2-L1-2026-10 | charge failed 2026-11-01, not collected within 14 days; C2 suspended |
| S25 | C-38 | 2026-05-05 | AWS-2026-05 | AWS paid 3700.00; invoices less fees come to 3783.00 (short by 83.00); difference left in AR or unapplied |
| S28 | C-04 | 2026-04-05 | a-cpu-04-05 | duplicate usage event_id ignored |
| S28 | C-43 | 2026-04-10 | svc-c/compute | reading held, not billed: service is not registered to a contract |
| S28 | C-42 | 2026-04-13 | svc-a/compute | product metered 10000 on 2026-04-12, billing received 6000: 4000 missing, worth 22.00 |
| S28 | C-44 | 2026-04-18 | svc-a/storage | daily meter reported nothing for 2026-04-17 |
| S28 | C-45 | 2026-04-23 | K2/compute_minutes | marketplace rejected the 2026-04-22 metering record of 20000, worth 110.00: customer id not recognized |
| S28 | C-43 | 2026-04-25 | svc-a/vector_search | reading held, not billed: meter has no price on the contract |
| S28 | C-45 | 2026-04-28 | K2/compute_minutes | marketplace rejected the 2026-04-27 metering record of 20000, worth 110.00: record arrived outside the submission window |
| S28 | C-07 | 2026-05-03 | b-cpu-04-30b | usage dated in closed period 2026-04; booked to 2026-05 |

Each row is a potential defect the engine stopped, so none of it reached the ledger.

## Trial balance and roll-forward tie-out

| Scenario | Period ends checked | Debits = credits at each | Roll-forwards tie to GL | Debits at as-of | Credits at as-of |
|---|---|---|---|---|---|
| S01 | 3 | yes | yes | 120000.00 | 120000.00 |
| S02 | 4 | yes | yes | 40000.00 | 40000.00 |
| S03 | 2 | yes | yes | 2960.00 | 2960.00 |
| S04 | 2 | yes | yes | 12000.00 | 12000.00 |
| S05 | 3 | yes | yes | 10000.00 | 10000.00 |
| S06 | 4 | yes | yes | 45041.10 | 45041.10 |
| S07 | 1 | yes | yes | 2000.00 | 2000.00 |
| S08 | 2 | yes | yes | 1500.00 | 1500.00 |
| S09 | 2 | yes | yes | 11400.00 | 11400.00 |
| S10 | 2 | yes | yes | 6000.00 | 6000.00 |
| S11 | 2 | yes | yes | 9000.00 | 9000.00 |
| S12 | 1 | yes | yes | 18000.00 | 18000.00 |
| S13 | 2 | yes | yes | 48000.00 | 48000.00 |
| S14 | 6 | yes | yes | 36500.00 | 36500.00 |
| S15 | 3 | yes | yes | 120000.00 | 120000.00 |
| S16 | 6 | yes | yes | 4000.00 | 4000.00 |
| S17 | 1 | yes | yes | 7200.00 | 7200.00 |
| S18 | 2 | yes | yes | 6000.00 | 6000.00 |
| S19 | 2 | yes | yes | 148200.00 | 148200.00 |
| S20 | 3 | yes | yes | 27000.00 | 27000.00 |
| S21 | 3 | yes | yes | 292.52 | 292.52 |
| S22 | 3 | yes | yes | 1833.50 | 1833.50 |
| S23 | 2 | yes | yes | 13200.00 | 13200.00 |
| S24 | 2 | yes | yes | 992.00 | 992.00 |
| S25 | 5 | yes | yes | 37493.40 | 37493.40 |
| S26 | 2 | yes | yes | 1388.00 | 1388.00 |
| S27 | 3 | yes | yes | 4255.00 | 4255.00 |
| S28 | 2 | yes | yes | 5650.50 | 5650.50 |

## AI-assisted cash application

| Model / prompt version | Suggestions | Auto-applied | Routed to review | Approved | Rejected |
|---|---|---|---|---|---|
| claude-haiku-5-5 / match-prompt-2026-12-01 | 3 | 1 | 2 | 1 | 1 |

The gate (controls/ai_policy.json) auto-applies only when confidence, amount, exact tie and payer all pass. The full trail, with rationale and reasons, is in ai_log.csv.

## Worked example: one invoice from contract to trial balance

Scenario S20, invoice `K1-L1-2026-01`. Every id below comes from this run's journal.csv.

1. **Contract.** K1 for customer C1, signed 2026-01-01, term 2026-01-01 to 2026-12-31. Credit check at signature passed (exposure within limit), so the contract became active.
2. **Invoice.** `K1-L1-2026-01` for 12000.00 dated 2026-01-01, due 2026-01-31 (billing trigger 2026-01-01). It was built from a billing source, not typed in.
3. **Journal entry for the invoice:** #1.
4. **Revenue releases** from DeferredRevenue at each period close: #7, #15, #21.
5. **Payment** `P-101` received 2026-01-28 (journal entries #3, #4). Cash was received into UnappliedCash and applied to the invoice in the same step because the remittance named it.
6. **Result.** Open AR on the invoice is 0.00. The trial balance at 2026-03-31 has debits equal to credits.

| Entry | Date | Memo | Debit | Credit |
|---|---|---|---|---|
| #1 | 2026-01-01 | Invoice K1-L1-2026-01 | AccountsReceivable 12000.00 | DeferredRevenue 12000.00 |
| #3 | 2026-01-28 | Cash received P-101 | Cash 12000.00 | UnappliedCash 12000.00 |
| #4 | 2026-01-28 | Apply P-101 | UnappliedCash 12000.00 | AccountsReceivable 12000.00 |
| #7 | 2026-01-31 | Recognize revenue K1-L1 | DeferredRevenue 1019.18 | SubscriptionRevenue 1019.18 |
| #15 | 2026-02-28 | Recognize revenue K1-L1 | DeferredRevenue 920.55 | SubscriptionRevenue 920.55 |
| #21 | 2026-03-31 | Recognize revenue K1-L1 | DeferredRevenue 1019.17 | SubscriptionRevenue 1019.17 |

Trial balance at 2026-03-31: debits 27000.00 = credits 27000.00.

## Files

Per scenario in `<id>/` and combined here: journal.csv, trial_balance.csv, rollforward_deferred_revenue.csv, rollforward_unbilled.csv, rollforward_ar.csv, aging.csv, invoices.csv, obligations.csv, payments.csv, contracts.csv, promo_ledger.csv, alerts.csv, billing_events.csv, payg.csv, credit_pools.csv, meter_flow.csv, meter_readings.csv, meter_exceptions.csv, marketplace_metering.csv, clocks.csv, flow.csv, checks.csv, control_results.csv, exceptions.csv, ai_log.csv, ai_policy.sha256.
