//! Lots held at cost in one account.

use rust_decimal::Decimal;

use super::directive::Cost;
use crate::syntax::{Booking, Currency};

/// Units of one currency acquired together at one cost.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lot {
    /// Number of units; negative only under the `NONE` method.
    pub units: Decimal,
    /// Currency of the units.
    pub currency: Currency,
    /// Acquisition details.
    pub cost: Cost,
}

/// The lots of one account, oldest first.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Inventory {
    lots: Vec<Lot>,
}

impl Inventory {
    /// All lots.
    pub fn lots(&self) -> &[Lot] {
        &self.lots
    }

    /// Adds units to the lot with the same currency and cost, or starts a new lot.
    /// A lot that reaches zero units disappears.
    pub fn add(&mut self, units: Decimal, currency: &Currency, cost: &Cost) {
        let same = self
            .lots
            .iter_mut()
            .find(|l| &l.currency == currency && &l.cost == cost);
        match same {
            Some(lot) => lot.units += units,
            None => self.lots.push(Lot {
                units,
                currency: currency.clone(),
                cost: cost.clone(),
            }),
        }
        self.lots.retain(|l| !l.units.is_zero());
    }

    /// Replaces all lots of `currency` priced in `cost_currency` by one lot at
    /// their average cost, dated like the oldest of them.
    pub fn merge(&mut self, currency: &Currency, cost_currency: &Currency) {
        let (merged, rest): (Vec<Lot>, Vec<Lot>) = std::mem::take(&mut self.lots)
            .into_iter()
            .partition(|l| &l.currency == currency && &l.cost.currency == cost_currency);
        self.lots = rest;
        let units: Decimal = merged.iter().map(|l| l.units).sum();
        let total: Decimal = merged.iter().map(|l| l.units * l.cost.number).sum();
        let first = merged.iter().map(|l| l.cost.date).min();
        if let (Some(date), false) = (first, units.is_zero()) {
            let cost = Cost {
                number: total / units,
                currency: cost_currency.clone(),
                date,
                label: None,
            };
            self.lots.push(Lot {
                units,
                currency: currency.clone(),
                cost,
            });
        }
    }

    /// Whether reducing `units` of `currency` takes from existing lots: there
    /// are lots of that currency with the opposite sign and the method books.
    pub fn is_reduction(&self, units: Decimal, currency: &Currency, booking: Booking) -> bool {
        booking != Booking::None
            && self.lots.iter().any(|l| {
                &l.currency == currency && l.units.is_sign_negative() != units.is_sign_negative()
            })
    }
}
