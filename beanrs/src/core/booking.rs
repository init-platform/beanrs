//! Booking: completes transaction drafts in date order.
//!
//! For each draft: infer missing currencies, match reductions against lots,
//! fill the one missing number, then check that the weights balance within
//! the tolerance. A draft that fails is reported and left out.

use std::collections::{BTreeMap, HashMap};

use rust_decimal::Decimal;

use super::amount::Amount;
use super::diagnostic::{Code, Diagnostic};
use super::directive::{Cost, Directive, Kind, Posting, Transaction};
use super::inventory::Inventory;
use super::lower::{CostDraft, Draft, DraftPosting, Entry, PriceDraft};
use super::options::Options;
use super::reduce::{reduce, spec_per_unit, Failure};
use super::tolerance::{last_digit, Tolerances};
use crate::syntax::{Account, Booking, Currency};

/// What the `open` directives say about each account.
#[derive(Debug, Default)]
struct Accounts {
    booking: HashMap<Account, Booking>,
    currencies: HashMap<Account, Vec<Currency>>,
}

impl Accounts {
    fn from_entries(entries: &[Entry]) -> Self {
        let mut out = Self::default();
        for entry in entries {
            if let Entry::Ready(Directive {
                kind:
                    Kind::Open {
                        account,
                        currencies,
                        booking,
                    },
                ..
            }) = entry
            {
                out.currencies
                    .entry(account.clone())
                    .or_insert_with(|| currencies.clone());
                if let Some(b) = booking {
                    out.booking.entry(account.clone()).or_insert(*b);
                }
            }
        }
        out
    }
}

/// Books every draft of the sorted `entries`; other directives pass through.
pub fn book(entries: Vec<Entry>, options: &Options) -> (Vec<Directive>, Vec<Diagnostic>) {
    let accounts = Accounts::from_entries(&entries);
    let mut inventories: HashMap<Account, Inventory> = HashMap::new();
    let mut out = Vec::with_capacity(entries.len());
    let mut problems = Vec::new();
    for entry in entries {
        match entry {
            Entry::Ready(directive) => out.push(directive),
            Entry::Draft(draft) => match book_draft(&draft, &accounts, &inventories, options) {
                Ok((directive, touched, warning)) => {
                    inventories.extend(touched);
                    out.push(directive);
                    if let Some((code, message)) = warning {
                        problems.push(Diagnostic::new(code, message, draft.location));
                    }
                }
                Err((code, message)) => {
                    problems.push(Diagnostic::new(code, message, draft.location))
                }
            },
        }
    }
    (out, problems)
}

/// One posting while its transaction is booked.
enum Slot {
    /// Complete postings (a reduction may take several lots).
    Done(Vec<Posting>),
    /// The posting with the missing number.
    Hole(Box<DraftPosting>, Hole),
}

/// Which number a posting is missing.
enum Hole {
    /// The whole amount: one posting per currency left unbalanced.
    Units,
    /// The units number of a known currency.
    UnitsNumber(Currency),
    /// The units number of a posting converted at a known price.
    UnitsAtPrice(Currency, Amount),
    /// The per-unit cost of a new lot.
    CostNumber(Amount, CostDraft, Currency),
    /// The per-unit price.
    PriceNumber(Amount, Currency),
}

struct Booker<'a> {
    draft: &'a Draft,
    accounts: &'a Accounts,
    options: &'a Options,
    work: HashMap<Account, Inventory>,
}

/// A booked transaction, the inventories it touched and a problem that
/// does not drop it (a transaction that does not balance).
type Booked = (Directive, HashMap<Account, Inventory>, Option<Failure>);

fn book_draft(
    draft: &Draft,
    accounts: &Accounts,
    inventories: &HashMap<Account, Inventory>,
    options: &Options,
) -> Result<Booked, Failure> {
    let work = draft
        .postings
        .iter()
        .map(|p| {
            (
                p.account.clone(),
                inventories.get(&p.account).cloned().unwrap_or_default(),
            )
        })
        .collect();
    let mut booker = Booker {
        draft,
        accounts,
        options,
        work,
    };
    let slots = draft
        .postings
        .iter()
        .map(|p| booker.slot(p))
        .collect::<Result<Vec<_>, _>>()?;
    let tolerances = tolerances(draft, &booker, options);
    let postings = booker.fill(slots, &tolerances)?;
    let (postings, unbalanced) = check_balance(postings, &tolerances, draft, options);
    let txn = Transaction {
        flag: draft.flag,
        payee: draft.payee.clone(),
        narration: draft.narration.clone(),
        tags: draft.tags.clone(),
        links: draft.links.clone(),
        postings,
    };
    let directive = Directive {
        date: draft.date,
        kind: Kind::Transaction(txn),
        meta: draft.meta.clone(),
        location: draft.location,
    };
    Ok((directive, booker.work, unbalanced))
}

fn missing_currency(account: &Account) -> Failure {
    let message = format!("cannot tell the currency of the posting to {account}; write it");
    (Code::MissingCurrency, message)
}

fn cannot(message: &str) -> Failure {
    (Code::CannotInterpolate, message.to_owned())
}

impl Booker<'_> {
    fn booking(&self, account: &Account) -> Booking {
        self.accounts
            .booking
            .get(account)
            .copied()
            .unwrap_or(self.options.booking)
    }

    /// The units currency: written, or the only currency the account allows.
    fn currency(&self, p: &DraftPosting) -> Option<Currency> {
        p.currency.clone().or_else(
            || match self.accounts.currencies.get(&p.account)?.as_slice() {
                [only] => Some(only.clone()),
                _ => None,
            },
        )
    }

    /// The one currency the other postings weigh in, if they agree on one.
    fn only_other_currency(&self, p: &DraftPosting) -> Option<Currency> {
        let mut found: Option<Currency> = None;
        for other in self.draft.postings.iter().filter(|o| !std::ptr::eq(*o, p)) {
            let weight = match (&other.cost, &other.price) {
                (Some(c), _) => c.currency.clone(),
                (None, Some(pr)) => pr.currency.clone(),
                (None, None) => self.currency(other),
            };
            match (&found, weight) {
                (_, None) => {}
                (None, Some(c)) => found = Some(c),
                (Some(f), Some(c)) if *f == c => {}
                _ => return None,
            }
        }
        found
    }

    fn slot(&mut self, p: &DraftPosting) -> Result<Slot, Failure> {
        let has_extras = p.cost.is_some() || p.price.is_some();
        let currency = match (p.number, self.currency(p)) {
            (None, None) if has_extras => {
                return Err(cannot("a posting with a cost or price needs its units"))
            }
            (None, None) => return Ok(Slot::Hole(Box::new(p.clone()), Hole::Units)),
            (Some(_), None) => match self.only_other_currency(p) {
                Some(c) => c,
                None => return Err(missing_currency(&p.account)),
            },
            (_, Some(c)) => c,
        };
        let price = price_state(p)?;
        let Some(number) = p.number else {
            return units_hole(p, currency, price);
        };
        let units = Amount::new(number, currency);
        match &p.cost {
            Some(spec) => self.at_cost(p, units, spec, price),
            None => Ok(priced(p, units, price)),
        }
    }

    fn at_cost(
        &mut self,
        p: &DraftPosting,
        units: Amount,
        spec: &CostDraft,
        price: PriceState,
    ) -> Result<Slot, Failure> {
        let price = match price {
            PriceState::Missing(_) => {
                return Err(cannot("a price next to a cost needs its number"))
            }
            PriceState::Known(a) => Some(a),
            PriceState::None => None,
        };
        let booking = self.booking(&p.account);
        let inventory = self.work.entry(p.account.clone()).or_default();
        if inventory.is_reduction(units.number, &units.currency, booking) {
            let taken = reduce(inventory, units.number, &units.currency, spec, booking)?;
            let postings = taken
                .into_iter()
                .map(|(n, cost)| {
                    posting(
                        p,
                        Amount::new(n, units.currency.clone()),
                        Some(cost),
                        price.clone(),
                    )
                })
                .collect();
            return Ok(Slot::Done(postings));
        }
        self.augment(p, units, spec, price)
    }

    fn augment(
        &mut self,
        p: &DraftPosting,
        units: Amount,
        spec: &CostDraft,
        price: Option<Amount>,
    ) -> Result<Slot, Failure> {
        let currency = spec
            .currency
            .clone()
            .ok_or_else(|| missing_currency(&p.account))?;
        let Some(number) = spec_per_unit(spec, units.number) else {
            return Ok(Slot::Hole(
                Box::new(p.clone()),
                Hole::CostNumber(units, spec.clone(), currency),
            ));
        };
        let cost = self.new_lot(number, currency, spec);
        self.work
            .entry(p.account.clone())
            .or_default()
            .add(units.number, &units.currency, &cost);
        Ok(Slot::Done(vec![posting(p, units, Some(cost), price)]))
    }

    fn new_lot(&self, number: Decimal, currency: Currency, spec: &CostDraft) -> Cost {
        Cost {
            number,
            currency,
            date: spec.date.unwrap_or(self.draft.date),
            label: spec.label.clone(),
        }
    }

    /// Fills the hole, if any, from the residual of the other postings.
    fn fill(&mut self, slots: Vec<Slot>, tolerances: &Tolerances) -> Result<Vec<Posting>, Failure> {
        let holes = slots.iter().filter(|s| matches!(s, Slot::Hole(..))).count();
        if holes > 1 {
            return Err(cannot("only one number of a transaction may be left out"));
        }
        let residual = residual(
            slots.iter().flat_map(|s| match s {
                Slot::Done(ps) => ps.as_slice(),
                Slot::Hole(..) => &[],
            }),
            self.draft,
        );
        let mut out = Vec::new();
        for slot in slots {
            match slot {
                Slot::Done(ps) => out.extend(ps),
                Slot::Hole(p, hole) => out.extend(self.fill_hole(&p, hole, &residual, tolerances)?),
            }
        }
        Ok(out)
    }

    fn fill_hole(
        &mut self,
        p: &DraftPosting,
        hole: Hole,
        residual: &BTreeMap<Currency, Decimal>,
        tolerances: &Tolerances,
    ) -> Result<Vec<Posting>, Failure> {
        let left = |c: &Currency| -residual.get(c).copied().unwrap_or_default();
        let round = |n: Decimal, c: &Currency| tolerances.round(n, c, self.options);
        let filled = match hole {
            Hole::Units => residual
                .iter()
                .filter(|(_, n)| !n.is_zero())
                .map(|(c, n)| posting(p, Amount::new(round(-*n, c), c.clone()), None, None))
                .collect(),
            Hole::UnitsNumber(c) => {
                vec![posting(p, Amount::new(round(left(&c), &c), c), None, None)]
            }
            Hole::UnitsAtPrice(c, price) => {
                let number = divide(left(&price.currency), price.number)?;
                vec![posting(
                    p,
                    Amount::new(round(number, &c), c),
                    None,
                    Some(price),
                )]
            }
            Hole::CostNumber(units, spec, c) => {
                let number = unsigned_quotient(left(&c), units.number)?;
                let cost = self.new_lot(number, c, &spec);
                self.work.entry(p.account.clone()).or_default().add(
                    units.number,
                    &units.currency,
                    &cost,
                );
                vec![posting(p, units, Some(cost), None)]
            }
            Hole::PriceNumber(units, c) => {
                let number = unsigned_quotient(left(&c), units.number)?;
                vec![posting(p, units, None, Some(Amount::new(number, c)))]
            }
        };
        Ok(filled)
    }
}

/// The state of the price of one posting.
enum PriceState {
    None,
    Known(Amount),
    Missing(Currency),
}

/// The per-unit price; `@@` totals are divided by the units.
fn price_state(p: &DraftPosting) -> Result<PriceState, Failure> {
    let Some(PriceDraft {
        total,
        number,
        currency,
    }) = &p.price
    else {
        return Ok(PriceState::None);
    };
    match (number, currency) {
        (Some(_), None) => Err(missing_currency(&p.account)),
        (None, Some(c)) => Ok(PriceState::Missing(c.clone())),
        (None, None) => Err(cannot("a price needs a number or a currency")),
        (Some(n), Some(c)) => {
            let per_unit = match (total, p.number) {
                (false, _) => *n,
                (true, Some(units)) if !units.is_zero() => n / units.abs(),
                (true, _) => return Err(cannot("a total price needs the units")),
            };
            Ok(PriceState::Known(Amount::new(per_unit, c.clone())))
        }
    }
}

fn units_hole(p: &DraftPosting, currency: Currency, price: PriceState) -> Result<Slot, Failure> {
    let hole = match (price, &p.cost) {
        (_, Some(_)) => return Err(cannot("a posting held at cost needs its units")),
        (PriceState::Known(price), None) => Hole::UnitsAtPrice(currency, price),
        (PriceState::Missing(_), None) => {
            return Err(cannot("units and price cannot both be left out"))
        }
        (PriceState::None, None) => Hole::UnitsNumber(currency),
    };
    Ok(Slot::Hole(Box::new(p.clone()), hole))
}

fn priced(p: &DraftPosting, units: Amount, price: PriceState) -> Slot {
    match price {
        PriceState::None => Slot::Done(vec![posting(p, units, None, None)]),
        PriceState::Known(a) => Slot::Done(vec![posting(p, units, None, Some(a))]),
        PriceState::Missing(c) => Slot::Hole(Box::new(p.clone()), Hole::PriceNumber(units, c)),
    }
}

fn posting(p: &DraftPosting, units: Amount, cost: Option<Cost>, price: Option<Amount>) -> Posting {
    Posting {
        account: p.account.clone(),
        units,
        cost,
        price,
        flag: p.flag,
        meta: p.meta.clone(),
        location: p.location,
    }
}

fn divide(a: Decimal, b: Decimal) -> Result<Decimal, Failure> {
    a.checked_div(b)
        .ok_or_else(|| cannot("cannot divide by zero units"))
}

/// A cost or price filled from the residual must not come out negative.
fn unsigned_quotient(a: Decimal, b: Decimal) -> Result<Decimal, Failure> {
    let q = divide(a, b)?;
    match q.is_sign_negative() && !q.is_zero() {
        true => Err((
            Code::NegativeCost,
            format!("the filled-in cost or price would be negative: {q}"),
        )),
        false => Ok(q),
    }
}

/// Sum of weights per currency.
///
/// A posting written with an `@@` total weighs exactly that total, so the
/// division into a per-unit price leaves no rounding residue.
fn residual<'a>(
    postings: impl IntoIterator<Item = &'a Posting>,
    draft: &Draft,
) -> BTreeMap<Currency, Decimal> {
    let mut sums: BTreeMap<Currency, Decimal> = BTreeMap::new();
    for p in postings {
        let w = written_total(p, draft).unwrap_or_else(|| p.weight());
        *sums.entry(w.currency).or_default() += w.number;
    }
    sums
}

/// The weight of a posting priced with an `@@` total, as written.
fn written_total(p: &Posting, draft: &Draft) -> Option<Amount> {
    if p.cost.is_some() {
        return None;
    }
    let price = p.price.as_ref()?;
    let written = draft.postings.iter().find(|d| d.location == p.location)?;
    match &written.price {
        Some(PriceDraft {
            total: true,
            number: Some(total),
            ..
        }) if written.number.is_some() => {
            let signed = if p.units.number.is_sign_negative() {
                -*total
            } else {
                *total
            };
            Some(Amount::new(signed, price.currency.clone()))
        }
        _ => None,
    }
}

fn tolerances(draft: &Draft, booker: &Booker, options: &Options) -> Tolerances {
    let written: Vec<(Currency, Decimal)> = draft
        .postings
        .iter()
        .filter_map(|p| Some((booker.currency(p)?, p.number?)))
        .collect();
    let cost_terms: Vec<(Currency, Decimal)> =
        draft.postings.iter().filter_map(cost_term).collect();
    Tolerances::infer(
        written.iter().map(|(c, n)| (c, *n)),
        cost_terms.iter().map(|(c, n)| (c, *n)),
        options,
    )
}

/// `last digit of units × cost or price` in the cost or price currency.
fn cost_term(p: &DraftPosting) -> Option<(Currency, Decimal)> {
    let units = p.number?;
    let (number, currency) = match (&p.cost, &p.price) {
        (Some(c), _) => (spec_per_unit(c, units)?, c.currency.clone()?),
        (None, Some(pr)) if !pr.total => (pr.number?, pr.currency.clone()?),
        _ => return None,
    };
    Some((currency, last_digit(units) * number))
}

/// Checks the weights; with `account_rounding` set, posts the residual there.
/// A transaction that does not balance is kept as written, with a problem.
fn check_balance(
    mut postings: Vec<Posting>,
    tolerances: &Tolerances,
    draft: &Draft,
    options: &Options,
) -> (Vec<Posting>, Option<Failure>) {
    let residual = residual(&postings, draft);
    let off: Vec<String> = residual
        .iter()
        .filter(|(c, n)| n.abs() > tolerances.get(c, options))
        .map(|(c, n)| format!("{n} {c}"))
        .collect();
    if !off.is_empty() {
        let message = format!("transaction does not balance: {}", off.join(", "));
        return (postings, Some((Code::Unbalanced, message)));
    }
    let rounding = options.rounding_account();
    if let Some(account) = rounding {
        postings.extend(
            residual
                .into_iter()
                .filter(|(_, n)| !n.is_zero())
                .map(|(c, n)| Posting {
                    account: account.clone(),
                    units: Amount::new(-n, c),
                    cost: None,
                    price: None,
                    flag: None,
                    meta: Default::default(),
                    location: draft.location,
                }),
        );
    }
    (postings, None)
}
