//! How much imprecision a transaction or a balance assertion may have.
//!
//! Rules from the "Precision & Tolerances" document: a transaction infers a
//! tolerance per currency from the fractional digits of the units it writes
//! (half of the last digit by default, the coarsest one wins); costs and
//! prices do not count; integers give nothing, and then the default from the
//! `inferred_tolerance_default` option applies.

use std::collections::BTreeMap;

use rust_decimal::Decimal;

use super::options::Options;
use crate::syntax::Currency;

/// The value of one unit of the last digit of `n`: `0.01` for `12.34`.
pub fn last_digit(n: Decimal) -> Decimal {
    Decimal::new(1, n.scale())
}

/// Tolerances per currency for one transaction.
#[derive(Debug, Clone, Default)]
pub struct Tolerances {
    inferred: BTreeMap<Currency, Decimal>,
    /// Fewest fractional digits written per currency (the coarsest precision).
    digits: BTreeMap<Currency, u32>,
}

impl Tolerances {
    /// Infers tolerances from written units, and from costs and prices if the option asks.
    pub fn infer<'a>(
        units: impl IntoIterator<Item = (&'a Currency, Decimal)>,
        cost_terms: impl IntoIterator<Item = (&'a Currency, Decimal)>,
        options: &Options,
    ) -> Self {
        let mut inferred: BTreeMap<Currency, Decimal> = BTreeMap::new();
        let mut digits: BTreeMap<Currency, u32> = BTreeMap::new();
        for (currency, number) in units {
            if number.scale() == 0 {
                continue;
            }
            let slot = digits.entry(currency.clone()).or_insert(number.scale());
            *slot = (*slot).min(number.scale());
            let tolerance = last_digit(number) * options.tolerance_multiplier;
            let slot = inferred.entry(currency.clone()).or_default();
            *slot = (*slot).max(tolerance);
        }
        if options.infer_tolerance_from_cost {
            add_cost_terms(&mut inferred, cost_terms, options);
        }
        Self { inferred, digits }
    }

    /// The tolerance for `currency`: inferred, else the default option.
    pub fn get(&self, currency: &Currency, options: &Options) -> Decimal {
        if options.legacy_fixed_tolerances {
            return Decimal::new(5, 3);
        }
        self.inferred
            .get(currency)
            .copied()
            .unwrap_or_else(|| options.default_tolerance(currency))
    }

    /// The tolerance inferred from the numbers of the transaction, if any.
    pub fn inferred(&self, currency: &Currency) -> Option<Decimal> {
        self.inferred.get(currency).copied()
    }
}

/// Sums `last digit of units × cost or price × multiplier` per cost currency
/// and keeps it when it is wider than what the units gave.
fn add_cost_terms<'a>(
    inferred: &mut BTreeMap<Currency, Decimal>,
    terms: impl IntoIterator<Item = (&'a Currency, Decimal)>,
    options: &Options,
) {
    let mut sums: BTreeMap<Currency, Decimal> = BTreeMap::new();
    for (currency, term) in terms {
        *sums.entry(currency.clone()).or_default() += term * options.tolerance_multiplier;
    }
    for (currency, sum) in sums {
        let slot = inferred.entry(currency).or_default();
        *slot = (*slot).max(sum);
    }
}

/// Tolerance of a balance assertion: explicit, else one unit of the last
/// digit (twice the multiplier), else the default option for integers.
pub fn balance_tolerance(
    number: Decimal,
    explicit: Option<Decimal>,
    currency: &Currency,
    options: &Options,
) -> Decimal {
    if let Some(t) = explicit {
        return t;
    }
    if options.legacy_fixed_tolerances {
        return Decimal::new(15, 3);
    }
    match number.scale() {
        0 => options.default_tolerance(currency),
        _ => last_digit(number) * options.tolerance_multiplier * Decimal::TWO,
    }
}

impl Tolerances {
    /// Rounds an interpolated number of `currency`: to the coarsest precision
    /// written in the transaction, else to the precision of the default
    /// tolerance; a zero default keeps the number whole.
    pub fn round(&self, number: Decimal, currency: &Currency, options: &Options) -> Decimal {
        if let Some(digits) = self.digits.get(currency) {
            return number.round_dp(*digits);
        }
        let default = options.default_tolerance(currency);
        match default.is_zero() {
            true => number,
            false => number.round_dp(default.normalize().scale()),
        }
    }
}
