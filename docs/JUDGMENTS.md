# Accounting judgments

Where DESIGN.md left a treatment open. One line each: topic | treatment chosen | why.
All policies are illustrative, not accounting advice.

- Credit exposure | open AR plus deductions still owed, plus fixed-fee lines of the new contract; usage and commit lines excluded; exposure equal to the limit passes | usage is variable consideration; a limit is a ceiling, not a strict less-than.
- Installment billing dates | service periods count from the start date (start + n months), the first invoice on the start date; the last installment absorbs the rounding cent | matches "first invoice on start date" and keeps the schedule summing exactly.
- Commit minimum in a partial month | prorated by days in the month the contract is in effect, rounded to cents | a full minimum for a 10-day month would overbill; full months are unaffected.
- Usage and commit dating | revenue accrual is dated the period end; the invoice is dated the close_period event date | keeps revenue in the right period even when the close runs a few days late.
- Prepaid credits | drawn down by usage lines only (not commit lines), at the rated price, at period close; usage in the month of expiry draws first, then the remainder expires | simple and predictable; breakage is recognized at expiry (remote-likelihood method).
- Prepaid credit pack in a credit memo | credited against UsageRevenue, the stream credits are drawn into | credits are consumed as usage.
- SSP reallocation | across subscription, services, data license and data access lines that carry an ssp; the last line takes the rounding remainder; prepaid credits and usage are excluded | ASC 606 step 4 relative-SSP method, with the usage allocation exception.
- Modification (upgrade/downgrade) | prospective: revenue earned before the effective date is kept; the unearned remainder plus the billed delta is spread over the remaining days; one invoice for single-invoice terms, installments from the effective date change by delta / n otherwise | the ASC 606 "separate contract vs. prospective" choice; prospective is the common SaaS treatment.
- Modification before a period is closed vs after | revenue for an already-closed month is not restated; a catch-up posts at the next close | closed periods stay closed.
- Short-pay | a residual moves to DeductionsReceivable only on invoices that received cash from that payment and only when the bank line has a reason; otherwise it stays in AR | an invoice that got no cash is unpaid, not short-paid.
- Remittance to an unknown invoice or another customer's invoice | ignored and noted; the cash stays unapplied | never apply cash to the wrong customer on a rule match.
- Credit memo from a dispute | relieves the deduction first, then AR; debits the invoice's own revenue stream even if some of it is still deferred | follows the posting table in DESIGN.md; netting against deferred revenue is out of scope.
- Write-off | takes from deductions first, then AR; the allowance may go to a debit balance if it was not provisioned first | the engine records what happened; reserving is a separate decision.
- Contract assets and liabilities | gross by account, not netted per contract | netting for presentation is out of scope (see README limits).
- Usage dated in a closed period | booked to the next open period and flagged (C-07); the usage date is the event date | the scenario format has one date per event.
- Usage anomaly | a period over 3x the average of prior periods (needs at least 2) is flagged in the evidence; the invoice is still issued, unless pre-bill review is on, which holds it | DESIGN 8.5 and 17.2.
- Provisioning clock | tracked only for contracts that have a provision event in the scenario | contracts that never provision (for example data licenses) would otherwise look permanently late.
- Billing lag | billing trigger (schedule date or period end) to invoice date; non-zero only after a credit-hold release or a late close | shows the cost of a hold in the flow table.
- Flow table | average work in progress is sampled daily from the stage's first start to the as-of date; implied cycle time = WIP / throughput | open items make implied and measured differ, which is the point of the table.
- DSO | (AR + deductions still owed) / invoices in the trailing 90 days x 90 | the simple form allowed by DESIGN.
- AI ground truth (C-16) | the scenario's `correct` flag when present; otherwise right customer and exact amount tie to the invoice | S18 and S19 carry no flag.
- Reviewer who changed the AI policy (C-17) | the review is refused, logged as a caught exception, and the suggestion stays pending | the segregation rule is enforced, not just reported.
- Payment terms | "net N" or "due on receipt" (net 0); no early-payment discounts | per DESIGN 3.4.
