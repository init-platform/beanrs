//! Matching a reducing posting against the lots of an account.

use rust_decimal::Decimal;

use super::diagnostic::Code;
use super::directive::Cost;
use super::inventory::{Inventory, Lot};
use super::lower::CostDraft;
use crate::syntax::{Booking, Currency};

/// A failure with its code and message.
pub type Failure = (Code, String);

/// Parts of the lots taken by one reduction: signed units and the lot cost.
pub type Taken = Vec<(Decimal, Cost)>;

/// Takes `units` (signed against the lots) of `currency` from `inventory`.
///
/// The lots are filtered by the cost, date and label written in `spec`.
/// One match is reduced; several matches are reduced together when their
/// total equals the reduction; otherwise the booking method decides.
pub fn reduce(
    inventory: &mut Inventory,
    units: Decimal,
    currency: &Currency,
    spec: &CostDraft,
    booking: Booking,
) -> Result<Taken, Failure> {
    if booking == Booking::Average || spec.merge {
        merge_for(inventory, units, currency, spec);
    }
    let matches: Vec<Lot> = inventory
        .lots()
        .iter()
        .filter(|l| opposite(l, units, currency) && fits(l, spec, units))
        .cloned()
        .collect();
    let taken = choose(&matches, units, currency, booking)?;
    for (number, cost) in &taken {
        inventory.add(*number, currency, cost);
    }
    Ok(taken)
}

fn merge_for(inventory: &mut Inventory, units: Decimal, currency: &Currency, spec: &CostDraft) {
    let cost_currency = spec.currency.clone().or_else(|| {
        let lot = inventory
            .lots()
            .iter()
            .find(|l| opposite(l, units, currency))?;
        Some(lot.cost.currency.clone())
    });
    if let Some(cost_currency) = cost_currency {
        inventory.merge(currency, &cost_currency);
    }
}

fn opposite(lot: &Lot, units: Decimal, currency: &Currency) -> bool {
    &lot.currency == currency && lot.units.is_sign_negative() != units.is_sign_negative()
}

/// Whether a lot matches everything the cost spec says.
fn fits(lot: &Lot, spec: &CostDraft, units: Decimal) -> bool {
    let per_unit = spec_per_unit(spec, units);
    let number_ok = per_unit.is_none_or(|n| n == lot.cost.number);
    let currency_ok = spec
        .currency
        .as_ref()
        .is_none_or(|c| c == &lot.cost.currency);
    let date_ok = spec.date.is_none_or(|d| d == lot.cost.date);
    let label_ok = spec
        .label
        .as_ref()
        .is_none_or(|l| Some(l) == lot.cost.label.as_ref());
    number_ok && currency_ok && date_ok && label_ok
}

/// The per-unit cost a spec names, from `{n}`, `{{t}}` or `{n # t}`.
pub fn spec_per_unit(spec: &CostDraft, units: Decimal) -> Option<Decimal> {
    let share = |t: Decimal| (!units.is_zero()).then(|| t / units.abs());
    match (spec.per_unit, spec.total) {
        (Some(n), Some(t)) => Some(n + share(t)?),
        (Some(n), None) => Some(n),
        (None, Some(t)) => share(t),
        (None, None) => None,
    }
}

fn choose(
    matches: &[Lot],
    units: Decimal,
    currency: &Currency,
    booking: Booking,
) -> Result<Taken, Failure> {
    let total: Decimal = matches.iter().map(|l| l.units).sum();
    match matches {
        [] => Err((
            Code::NoMatchingLot,
            format!("no lot of {currency} matches this reduction"),
        )),
        [lot] => take_from_one(lot, units),
        _ if total == -units => Ok(matches.iter().map(|l| (-l.units, l.cost.clone())).collect()),
        _ => by_method(matches, units, currency, booking),
    }
}

fn take_from_one(lot: &Lot, units: Decimal) -> Result<Taken, Failure> {
    if units.abs() > lot.units.abs() {
        let message = format!(
            "not enough units: reducing {} {} from a lot of {}",
            units.abs(),
            lot.currency,
            lot.units.abs()
        );
        return Err((Code::NotEnoughUnits, message));
    }
    Ok(vec![(units, lot.cost.clone())])
}

fn by_method(
    matches: &[Lot],
    units: Decimal,
    currency: &Currency,
    booking: Booking,
) -> Result<Taken, Failure> {
    let mut ordered: Vec<&Lot> = matches.iter().collect();
    match booking {
        Booking::Fifo => ordered.sort_by_key(|l| l.cost.date),
        Booking::Lifo => ordered.sort_by_key(|l| std::cmp::Reverse(l.cost.date)),
        _ => {
            let message = format!(
                "{} lots of {currency} match this reduction; name the lot or use FIFO/LIFO",
                matches.len()
            );
            return Err((Code::AmbiguousMatch, message));
        }
    }
    take_in_order(&ordered, units, currency)
}

fn take_in_order(lots: &[&Lot], units: Decimal, currency: &Currency) -> Result<Taken, Failure> {
    let mut left = units.abs();
    let mut taken = Vec::new();
    for lot in lots {
        if left.is_zero() {
            break;
        }
        let part = left.min(lot.units.abs());
        left -= part;
        let signed = if units.is_sign_negative() {
            -part
        } else {
            part
        };
        taken.push((signed, lot.cost.clone()));
    }
    if !left.is_zero() {
        let message =
            format!("not enough units of {currency}: {left} more than the matching lots hold");
        return Err((Code::NotEnoughUnits, message));
    }
    Ok(taken)
}
