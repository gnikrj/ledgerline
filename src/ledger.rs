//! The general ledger: accounts, balanced entries, append-only posting, trial balance.
//!
//! Control C-03: a `BalancedEntry` can only be created through `BalancedEntry::new`,
//! which rejects any entry whose debits don't equal its credits. Its fields are private,
//! so code outside this module cannot build an unbalanced one (see
//! tests/compile_fail/unbalanced_entry.rs).

use crate::money::Money;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Account {
    Cash,
    AccountsReceivable,
    UnbilledReceivable,
    DeductionsReceivable,
    AllowanceForCreditLoss,
    DeferredRevenue,
    UnappliedCash,
    SubscriptionRevenue,
    UsageRevenue,
    ServicesRevenue,
    DataLicenseRevenue,
    DataAccessRevenue,
    BreakageRevenue,
    BadDebtExpense,
    /// Marketplace fees: a selling cost when the seller is the principal (section 14.4).
    MarketplaceFees,
    /// Fees accrued on marketplace invoices, settled when the marketplace pays out net.
    AccruedMarketplaceFees,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountType {
    Asset,
    ContraAsset,
    Liability,
    Revenue,
    Expense,
}

impl Account {
    pub const ALL: [Account; 16] = [
        Account::Cash,
        Account::AccountsReceivable,
        Account::UnbilledReceivable,
        Account::DeductionsReceivable,
        Account::AllowanceForCreditLoss,
        Account::DeferredRevenue,
        Account::UnappliedCash,
        Account::SubscriptionRevenue,
        Account::UsageRevenue,
        Account::ServicesRevenue,
        Account::DataLicenseRevenue,
        Account::DataAccessRevenue,
        Account::BreakageRevenue,
        Account::BadDebtExpense,
        Account::MarketplaceFees,
        Account::AccruedMarketplaceFees,
    ];

    pub fn account_type(self) -> AccountType {
        use Account::*;
        match self {
            Cash | AccountsReceivable | UnbilledReceivable | DeductionsReceivable => AccountType::Asset,
            AllowanceForCreditLoss => AccountType::ContraAsset,
            DeferredRevenue | UnappliedCash | AccruedMarketplaceFees => AccountType::Liability,
            SubscriptionRevenue | UsageRevenue | ServicesRevenue | DataLicenseRevenue
            | DataAccessRevenue | BreakageRevenue => AccountType::Revenue,
            BadDebtExpense | MarketplaceFees => AccountType::Expense,
        }
    }

    /// True for accounts whose normal balance is a debit.
    pub fn is_debit_normal(self) -> bool {
        matches!(self.account_type(), AccountType::Asset | AccountType::Expense)
    }

    pub fn name(self) -> &'static str {
        use Account::*;
        match self {
            Cash => "Cash",
            AccountsReceivable => "AccountsReceivable",
            UnbilledReceivable => "UnbilledReceivable",
            DeductionsReceivable => "DeductionsReceivable",
            AllowanceForCreditLoss => "AllowanceForCreditLoss",
            DeferredRevenue => "DeferredRevenue",
            UnappliedCash => "UnappliedCash",
            SubscriptionRevenue => "SubscriptionRevenue",
            UsageRevenue => "UsageRevenue",
            ServicesRevenue => "ServicesRevenue",
            DataLicenseRevenue => "DataLicenseRevenue",
            DataAccessRevenue => "DataAccessRevenue",
            BreakageRevenue => "BreakageRevenue",
            BadDebtExpense => "BadDebtExpense",
            MarketplaceFees => "MarketplaceFees",
            AccruedMarketplaceFees => "AccruedMarketplaceFees",
        }
    }

    pub fn from_name(s: &str) -> Option<Account> {
        Account::ALL.into_iter().find(|a| a.name() == s)
    }
}

impl fmt::Display for Account {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Side {
    Debit,
    Credit,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Line {
    pub account: Account,
    pub side: Side,
    pub amount: Money,
}

impl Line {
    pub fn debit(account: Account, amount: Money) -> Line {
        Line { account, side: Side::Debit, amount }
    }
    pub fn credit(account: Account, amount: Money) -> Line {
        Line { account, side: Side::Credit, amount }
    }
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum LedgerError {
    #[error("entry has no lines")]
    Empty,
    #[error("entry line has a negative amount ({0})")]
    NegativeAmount(Money),
    #[error("entry amounts must be whole cents ({0})")]
    FractionalCents(Money),
    #[error("entry does not balance: debits {debits}, credits {credits}")]
    Unbalanced { debits: Money, credits: Money },
}

/// A journal entry that is proven to balance. Fields are private on purpose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BalancedEntry {
    date: NaiveDate,
    memo: String,
    source: String,
    lines: Vec<Line>,
}

impl BalancedEntry {
    /// The only way to create an entry. Zero-amount lines are dropped; an entry whose
    /// lines are all zero is `Empty`.
    pub fn new(
        date: NaiveDate,
        memo: impl Into<String>,
        source: impl Into<String>,
        lines: Vec<Line>,
    ) -> Result<BalancedEntry, LedgerError> {
        let lines: Vec<Line> = lines.into_iter().filter(|l| !l.amount.is_zero()).collect();
        if lines.is_empty() {
            return Err(LedgerError::Empty);
        }
        for l in &lines {
            if l.amount.is_negative() {
                return Err(LedgerError::NegativeAmount(l.amount));
            }
            if l.amount.round_cents() != l.amount {
                return Err(LedgerError::FractionalCents(l.amount));
            }
        }
        let debits: Money = lines.iter().filter(|l| l.side == Side::Debit).map(|l| l.amount).sum();
        let credits: Money = lines.iter().filter(|l| l.side == Side::Credit).map(|l| l.amount).sum();
        if debits != credits {
            return Err(LedgerError::Unbalanced { debits, credits });
        }
        Ok(BalancedEntry { date, memo: memo.into(), source: source.into(), lines })
    }

    /// Two-line convenience: debit one account, credit another, same amount.
    pub fn simple(
        date: NaiveDate,
        memo: impl Into<String>,
        source: impl Into<String>,
        debit: Account,
        credit: Account,
        amount: Money,
    ) -> Result<BalancedEntry, LedgerError> {
        Self::new(date, memo, source, vec![Line::debit(debit, amount), Line::credit(credit, amount)])
    }

    pub fn date(&self) -> NaiveDate {
        self.date
    }
    pub fn memo(&self) -> &str {
        &self.memo
    }
    pub fn source(&self) -> &str {
        &self.source
    }
    pub fn lines(&self) -> &[Line] {
        &self.lines
    }
}

/// An entry once posted: numbered, immutable.
#[derive(Debug, Clone)]
pub struct Posted {
    pub id: u64,
    pub entry: BalancedEntry,
}

/// Append-only. There is no edit or delete; corrections are new reversing entries.
#[derive(Debug, Default, Clone)]
pub struct Ledger {
    posted: Vec<Posted>,
}

impl Ledger {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn post(&mut self, entry: BalancedEntry) -> u64 {
        let id = self.posted.len() as u64 + 1;
        self.posted.push(Posted { id, entry });
        id
    }

    /// Convenience: build and post; an error means nothing was posted.
    pub fn post_simple(
        &mut self,
        date: NaiveDate,
        memo: impl Into<String>,
        source: impl Into<String>,
        debit: Account,
        credit: Account,
        amount: Money,
    ) -> Result<Option<u64>, LedgerError> {
        if amount.is_zero() {
            return Ok(None);
        }
        let e = BalancedEntry::simple(date, memo, source, debit, credit, amount)?;
        Ok(Some(self.post(e)))
    }

    pub fn entries(&self) -> &[Posted] {
        &self.posted
    }

    /// Balance in the account's natural sign (positive = normal balance), through `as_of` inclusive.
    pub fn balance(&self, account: Account, as_of: NaiveDate) -> Money {
        let mut dr = Money::ZERO;
        let mut cr = Money::ZERO;
        for p in self.posted.iter().filter(|p| p.entry.date <= as_of) {
            for l in p.entry.lines.iter().filter(|l| l.account == account) {
                match l.side {
                    Side::Debit => dr += l.amount,
                    Side::Credit => cr += l.amount,
                }
            }
        }
        if account.is_debit_normal() { dr - cr } else { cr - dr }
    }

    /// Activity (debits, credits) on an account within [from, to] inclusive.
    pub fn activity(&self, account: Account, from: NaiveDate, to: NaiveDate) -> (Money, Money) {
        let mut dr = Money::ZERO;
        let mut cr = Money::ZERO;
        for p in self.posted.iter().filter(|p| p.entry.date >= from && p.entry.date <= to) {
            for l in p.entry.lines.iter().filter(|l| l.account == account) {
                match l.side {
                    Side::Debit => dr += l.amount,
                    Side::Credit => cr += l.amount,
                }
            }
        }
        (dr, cr)
    }

    /// Trial balance as of a date: one row per account with a debit or credit column.
    pub fn trial_balance(&self, as_of: NaiveDate) -> TrialBalance {
        let mut rows = BTreeMap::new();
        for a in Account::ALL {
            let natural = self.balance(a, as_of);
            // express as a debit (+) / credit (-) signed amount
            let signed = if a.is_debit_normal() { natural } else { -natural };
            rows.insert(a, signed);
        }
        TrialBalance { as_of, rows }
    }
}

pub struct TrialBalance {
    pub as_of: NaiveDate,
    /// Debit-positive, credit-negative.
    pub rows: BTreeMap<Account, Money>,
}

impl TrialBalance {
    pub fn total_debits(&self) -> Money {
        self.rows.values().filter(|m| !m.is_negative()).sum()
    }
    pub fn total_credits(&self) -> Money {
        self.rows.values().filter(|m| m.is_negative()).map(|m| m.abs()).sum()
    }
    /// Control C-12.
    pub fn ties(&self) -> bool {
        self.total_debits() == self.total_credits()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn rejects_unbalanced() {
        let e = BalancedEntry::new(
            d("2026-01-31"),
            "bad",
            "test",
            vec![
                Line::debit(Account::AccountsReceivable, Money::parse("100.00")),
                Line::credit(Account::DeferredRevenue, Money::parse("99.99")),
            ],
        );
        assert!(matches!(e, Err(LedgerError::Unbalanced { .. })));
    }

    #[test]
    fn rejects_fractional_cents_and_negatives() {
        let e = BalancedEntry::simple(d("2026-01-31"), "m", "t", Account::Cash, Account::UnappliedCash, Money::parse("1.005"));
        assert!(matches!(e, Err(LedgerError::FractionalCents(_))));
        let e = BalancedEntry::simple(d("2026-01-31"), "m", "t", Account::Cash, Account::UnappliedCash, Money::parse("-5.00"));
        assert!(matches!(e, Err(LedgerError::NegativeAmount(_))));
    }

    #[test]
    fn balances_and_trial_balance_tie() {
        let mut gl = Ledger::new();
        gl.post_simple(d("2026-01-15"), "invoice", "K1-L1-2026-01", Account::AccountsReceivable, Account::DeferredRevenue, Money::parse("120000.00")).unwrap();
        gl.post_simple(d("2026-01-31"), "recognize", "K1-L1", Account::DeferredRevenue, Account::SubscriptionRevenue, Money::parse("5589.04")).unwrap();
        gl.post_simple(d("2026-02-10"), "cash", "P1", Account::Cash, Account::UnappliedCash, Money::parse("120000.00")).unwrap();

        assert_eq!(gl.balance(Account::DeferredRevenue, d("2026-01-31")), Money::parse("114410.96"));
        assert_eq!(gl.balance(Account::Cash, d("2026-01-31")), Money::ZERO); // time travel: not yet received
        assert_eq!(gl.balance(Account::Cash, d("2026-02-28")), Money::parse("120000.00"));
        let tb = gl.trial_balance(d("2026-02-28"));
        assert!(tb.ties());
        assert_eq!(tb.total_debits(), Money::parse("240000.00"));
    }
}
