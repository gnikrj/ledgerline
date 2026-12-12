//! Money: exact decimal dollars, never floating point.

use rust_decimal::{Decimal, RoundingStrategy};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::iter::Sum;
use std::ops::{Add, AddAssign, Neg, Sub, SubAssign};

/// A USD amount. Arithmetic is exact; `round_cents` uses banker's rounding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Money(pub Decimal);

impl Money {
    pub const ZERO: Money = Money(Decimal::ZERO);

    pub fn new(d: Decimal) -> Self {
        Money(d)
    }

    /// Parse "1234.56". Panics only in tests/fixtures; use `try_parse` for input.
    pub fn parse(s: &str) -> Money {
        Self::try_parse(s).unwrap_or_else(|| panic!("bad money: {s}"))
    }

    pub fn try_parse(s: &str) -> Option<Money> {
        s.trim().replace([',', '$'], "").parse::<Decimal>().ok().map(Money)
    }

    pub fn round_cents(self) -> Money {
        Money(self.0.round_dp_with_strategy(2, RoundingStrategy::MidpointNearestEven))
    }

    pub fn is_zero(self) -> bool {
        self.0.is_zero()
    }

    pub fn is_negative(self) -> bool {
        self.0.is_sign_negative() && !self.0.is_zero()
    }

    pub fn abs(self) -> Money {
        Money(self.0.abs())
    }

    pub fn min(self, other: Money) -> Money {
        if self <= other { self } else { other }
    }

    pub fn max(self, other: Money) -> Money {
        if self >= other { self } else { other }
    }

    /// Multiply by a decimal factor (e.g. a unit price × quantity, or a day ratio). Not rounded.
    pub fn times(self, factor: Decimal) -> Money {
        Money(self.0 * factor)
    }
}

impl fmt::Display for Money {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:.2}", self.0)
    }
}

impl Add for Money {
    type Output = Money;
    fn add(self, rhs: Money) -> Money {
        Money(self.0 + rhs.0)
    }
}
impl Sub for Money {
    type Output = Money;
    fn sub(self, rhs: Money) -> Money {
        Money(self.0 - rhs.0)
    }
}
impl Neg for Money {
    type Output = Money;
    fn neg(self) -> Money {
        Money(-self.0)
    }
}
impl AddAssign for Money {
    fn add_assign(&mut self, rhs: Money) {
        self.0 += rhs.0;
    }
}
impl SubAssign for Money {
    fn sub_assign(&mut self, rhs: Money) {
        self.0 -= rhs.0;
    }
}
impl Sum for Money {
    fn sum<I: Iterator<Item = Money>>(iter: I) -> Money {
        iter.fold(Money::ZERO, |a, b| a + b)
    }
}
impl<'a> Sum<&'a Money> for Money {
    fn sum<I: Iterator<Item = &'a Money>>(iter: I) -> Money {
        iter.fold(Money::ZERO, |a, b| a + *b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    #[test]
    fn exact_where_floats_drift() {
        // 0.1 + 0.2 == 0.3 exactly, unlike f64
        assert_eq!(Money::parse("0.10") + Money::parse("0.20"), Money::parse("0.30"));
    }

    #[test]
    fn bankers_rounding() {
        assert_eq!(Money(dec!(2.345)).round_cents(), Money(dec!(2.34)));
        assert_eq!(Money(dec!(2.355)).round_cents(), Money(dec!(2.36)));
    }

    #[test]
    fn parses_formatted() {
        assert_eq!(Money::parse("$1,234.50"), Money(dec!(1234.50)));
    }
}
