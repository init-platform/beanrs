//! A number of units of one currency.

use std::fmt;

use rust_decimal::Decimal;

use crate::syntax::Currency;

/// A number with its currency. Both are always present.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Amount {
    /// The number.
    pub number: Decimal,
    /// The currency.
    pub currency: Currency,
}

impl Amount {
    /// Creates an amount.
    pub fn new(number: Decimal, currency: Currency) -> Self {
        Self { number, currency }
    }

    /// The same amount with the opposite sign.
    pub fn neg(&self) -> Self {
        Self::new(-self.number, self.currency.clone())
    }
}

impl fmt::Display for Amount {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.number, self.currency)
    }
}
