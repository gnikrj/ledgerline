# Demoing Ledgerline

Three versions: a **3-minute console demo** (the best first impression), a **3-minute playground demo** (break things fast), and a **10-minute technical demo** for people who want to see the code. All tell the same story:

> Order-to-cash breaks at the hand-offs. Ledgerline models the whole path on one ledger, makes the key controls impossible to bypass, and proves it every run.

---

## A. Three minutes, in the console

Open the console (`/app/` on the site, or the "Open the console" button on the landing page). It's a synthetic company, Northbeam Data, running on the real engine in the browser. The calendar is always the current month, and today is the real date.

**1. The Overview (45 seconds).**
> "This is an AR and billing desk for a SaaS and data company. Every number comes from the engine replaying a year of contracts, usage, invoices and payments. 17 of 17 controls held, and these are the potential defects they caught."

Point at the KPI tiles and sparklines (open AR, DSO against an illustrative 45-day target, unapplied cash), then **Needs attention**: an AI match waiting for review, unapplied cash, an invoice past 30 days, a deduction and a credit hold.

**2. Work one item (60 seconds).** Go to **Cash application → AI review queue**. Approve the match.
> "The AI proposed this match at 78% confidence. Policy says 90% or better and under $50K to apply on its own, so it came to a person. I approve it, and it's logged with who and why."

Then **Record a payment**, and reuse an existing payment ID.
> "Same bank line twice. C-05 catches it. The toast says so, the cash isn't double-counted, and the books still tie."

**3. Analytics (60 seconds).** Open **Analytics**.
> "DSO is one number. This is where the time actually goes: payment terms take most of it, and late payers add the rest. Median invoice-to-cash fell from the mid-60s to the high 20s since September. The slowest 10% still take 48 days, so that's where collections should focus."

Switch the chips to **Year to date** to show the fall DSO spike and the recovery.

**4. Close (15 seconds).** Click **Go to month end**, then **Close** the month.
> "The close issues the usage invoices and posts the month's revenue under ASC 606. Billing isn't revenue, and the roll-forwards prove it."

Use **Reset demo** when you're done.

---

## A2. Three minutes, in the playground

Open the landing page and scroll to **Try to break it**. Everything runs locally in the browser.

**1. Set the scene (30 seconds).** Scenario **S20, month in the life**, is selected.
> "Three customers, three months: an annual subscription, usage billing, a short-pay and a payment with no remittance. This is the real engine compiled to WebAssembly, so nothing is going to a server."

Point at the green banner: *17 of 17 controls held; the trial balance ties at $27,000.00.*

**2. Break it (90 seconds).** Click, one at a time:
- **Send a bank line twice.** The same payment arrives twice, which happens with bank file re-sends.
  > "C-05 rejected the duplicate. Cash isn't double-counted, and the books still tie."
  Open the **Caught** tab: the new row is highlighted.
- **Cut every credit limit to $1,000.**
  > "Two of the three contracts can't go active now. They're on credit hold, so they never get billed. That's C-01. In the code, billing literally won't accept a contract that hasn't passed the check."
  Open **Invoices**: only the usage-only customer's invoices remain.
  > "That one passes because usage is variable. There's no fixed contract value to hold against the limit. That's a documented judgment, and in real life you'd add a usage cap."
  Open **Expected results**: numbers differ from the file, because the scenario changed, but every control still held.
- Click **Reset**.

**3. Time travel (30 seconds).** Drag the **Time travel** slider back to mid-February.
> "Every number is replayed from the event log, so I can see the books exactly as they stood on any past day: what was open, what was deferred."

**4. The AI gate (30 seconds).** Switch to **S19** and open the **AI log** tab.
> "AI only proposes cash matches. This one was 72% confident and this one was $72,000, so both went to a person. The policy is 90% confidence, $50K or less, an exact tie, and the right customer. Then switch to S18 and click **Drop the AI's confidence to 60%**: the same match now goes to review."

**Close:**
> "Every run writes an audit evidence pack: each control, what it tested, what it caught, and one invoice traced from contract to trial balance."
Link: `evidence/EVIDENCE.md` on GitHub.

---

## B. Ten minutes, with the code

Prerequisite: Rust installed, repo cloned.

**1. Run everything (1 minute).**
```
cargo run --release -- run scenarios --out evidence
```
> "20 SaaS and DaaS scenarios: subscriptions, usage tiers, minimum commits, prepaid credits that expire, an upgrade mid-term, data licenses vs data feeds. 103 expected results, matched to the cent."

**2. The evidence pack (2 minutes).** Open `evidence/EVIDENCE.md`.
- **Exceptions the controls caught**: 8 potential defects, each stopped before reaching the ledger.
- **Worked example**: invoice `K1-L1-2026-01` traced through journal entries #1, #3, #4, #7, #15 and #21.
  > "January and March both have 31 days, but earn $1,019.18 and $1,019.17. Revenue is a rounded running total, so the schedule always sums to exactly $12,000."

**3. Break it live (2 minutes).** Edit `scenarios/S20.json`: copy the first `payment` event and paste it right below. Rerun.
> "C-05 catches it, and the count of potential defects caught goes from 0 to 1. The books still tie."
Undo the edit (`git checkout scenarios/S20.json`).

**4. The controls the compiler enforces (3 minutes).** This is the moment people remember.
```
cargo test --test compile_fail
```
Open `tests/compile_fail/apply_payment_twice.rs`:
> "This code tries to apply the same payment twice. It doesn't fail a test. It doesn't compile. Applying a payment consumes it."

Then `tests/compile_fail/bill_draft_contract.rs`:
> "Billing takes a `Contract<Active>`. A draft hasn't passed the credit check, so it's a different type, and the compiler refuses."

Show the four error messages in the matching `.stderr` files.

**5. Design and judgment (2 minutes).** Open `docs/JUDGMENTS.md`.
> "Where the spec left an accounting choice open, each treatment and the reason is written down: prospective modifications, breakage at expiry, credit exposure. And the README lists what v1 simplifies."

**Close with what's next:** the terms and billing simulator (cash value of payment terms at your cost of capital, by credit rating), compiler-enforced advisory-only AI for credit and collections, and the quote-to-cash three-way match.

---

## Likely questions

- **"Is this production software?"** No. It's a transparent reference model with synthetic data and illustrative policies. The point is the control design and the measurement, not replacing a billing platform.
- **"Why Rust?"** So the most important controls are structural rather than procedural: they can't be skipped, only satisfied.
- **"Where does AI fit?"** Rules first; AI only for the residue, such as messy remittances; it proposes, the engine's controls decide, and every suggestion is logged with model and prompt version. Aligned with COSO (2026) on internal control over generative AI.
- **"How do you know the numbers are right?"** Every scenario's expected values were computed by hand, with the arithmetic in the scenario file, and the engine had to match all 103.
