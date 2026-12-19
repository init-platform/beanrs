//! `pad` and `balance`: fill accounts and check their balances, in date order.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use rust_decimal::Decimal;

use super::amount::Amount;
use super::diagnostic::{Code, Diagnostic, Location};
use super::directive::{Directive, Kind, Meta, Posting, Transaction};
use super::options::Options;
use super::tolerance::balance_tolerance;
use crate::syntax::{Account, Currency, Date, Flag};

/// A `pad` waiting for a balance assertion on its account.
struct PendingPad {
    index: usize,
    date: Date,
    source: Account,
    location: Location,
    /// Currencies already asserted after this pad; they are not padded again.
    settled: BTreeSet<Currency>,
    used: bool,
}

#[derive(Default)]
struct State {
    units: HashMap<Account, BTreeMap<Currency, Decimal>>,
    pads: HashMap<Account, PendingPad>,
    inserted: Vec<(usize, Directive)>,
    problems: Vec<Diagnostic>,
}

/// Inserts padding transactions and checks every balance assertion.
/// `directives` must be sorted.
pub fn pad_and_balance(
    directives: Vec<Directive>,
    options: &Options,
) -> (Vec<Directive>, Vec<Diagnostic>) {
    let mut state = State::default();
    for (index, directive) in directives.iter().enumerate() {
        match &directive.kind {
            Kind::Transaction(t) => state.post(&t.postings),
            Kind::Pad { account, source } => state.pad(index, directive, account, source),
            Kind::Balance {
                account,
                amount,
                tolerance,
            } => state.balance(directive, account, amount, *tolerance, options),
            _ => {}
        }
    }
    let leftover: Vec<PendingPad> = state.pads.drain().map(|(_, p)| p).collect();
    state
        .problems
        .extend(leftover.iter().filter(|p| !p.used).map(unused));
    state
        .problems
        .sort_by_key(|d| (d.location.file, d.location.span.start));
    (splice(directives, state.inserted), state.problems)
}

fn unused(pad: &PendingPad) -> Diagnostic {
    Diagnostic::new(
        Code::UnusedPad,
        "this pad never inserted anything",
        pad.location,
    )
}

/// Puts each inserted directive right after the directive at its index.
fn splice(directives: Vec<Directive>, mut inserted: Vec<(usize, Directive)>) -> Vec<Directive> {
    inserted.sort_by_key(|(i, _)| *i);
    let mut extra = inserted.into_iter().peekable();
    let mut out = Vec::with_capacity(directives.len());
    for (index, directive) in directives.into_iter().enumerate() {
        out.push(directive);
        while let Some((_, d)) = extra.next_if(|(i, _)| *i == index) {
            out.push(d);
        }
    }
    out
}

impl State {
    fn add(&mut self, account: &Account, amount: &Amount) {
        let slot = self.units.entry(account.clone()).or_default();
        *slot.entry(amount.currency.clone()).or_default() += amount.number;
    }

    fn post(&mut self, postings: &[Posting]) {
        for p in postings {
            self.add(&p.account, &p.units);
        }
    }

    fn pad(&mut self, index: usize, directive: &Directive, account: &Account, source: &Account) {
        let pending = PendingPad {
            index,
            date: directive.date,
            source: source.clone(),
            location: directive.location,
            settled: BTreeSet::new(),
            used: false,
        };
        let replaced = self.pads.insert(account.clone(), pending);
        self.problems
            .extend(replaced.filter(|p| !p.used).as_ref().map(unused));
    }

    /// Units of `currency` in `account` and its sub-accounts.
    fn total(&self, account: &Account, currency: &Currency) -> Decimal {
        self.units
            .iter()
            .filter(|(a, _)| a.is_within(account.as_str()))
            .filter_map(|(_, by_currency)| by_currency.get(currency))
            .sum()
    }

    fn balance(
        &mut self,
        directive: &Directive,
        account: &Account,
        expected: &Amount,
        explicit: Option<Decimal>,
        options: &Options,
    ) {
        let tolerance = balance_tolerance(expected.number, explicit, &expected.currency, options);
        let actual = self.total(account, &expected.currency);
        let difference = expected.number - actual;
        if difference.abs() > tolerance && !self.fill(account, expected, difference) {
            let message = format!(
                "balance of {account} is {actual} {currency}, expected {expected} ({difference:+} {currency})",
                currency = expected.currency,
            );
            self.problems.push(Diagnostic::new(
                Code::BalanceFailed,
                message,
                directive.location,
            ));
        }
        if let Some(pad) = self.pads.get_mut(account) {
            pad.settled.insert(expected.currency.clone());
        }
    }

    /// Pads `account` by `difference` if a pad is waiting for this currency.
    fn fill(&mut self, account: &Account, expected: &Amount, difference: Decimal) -> bool {
        let Some(pad) = self.pads.get_mut(account) else {
            return false;
        };
        if pad.settled.contains(&expected.currency) {
            return false;
        }
        pad.used = true;
        let amount = Amount::new(difference, expected.currency.clone());
        let directive = padding(
            account,
            &pad.source,
            &amount,
            expected,
            pad.date,
            pad.location,
        );
        let (index, source) = (pad.index, pad.source.clone());
        self.inserted.push((index, directive));
        self.add(account, &amount);
        self.add(&source, &amount.neg());
        true
    }
}

fn padding(
    account: &Account,
    source: &Account,
    amount: &Amount,
    expected: &Amount,
    date: Date,
    location: Location,
) -> Directive {
    let leg = |account: &Account, units: Amount| Posting {
        account: account.clone(),
        units,
        cost: None,
        price: None,
        flag: None,
        meta: Meta::default(),
        location,
    };
    let narration = format!("Padding for the balance of {expected}: {amount}");
    Directive {
        date,
        kind: Kind::Transaction(Transaction {
            flag: Flag::PADDING,
            payee: None,
            narration: Some(narration),
            tags: Vec::new(),
            links: Vec::new(),
            postings: vec![leg(account, amount.clone()), leg(source, amount.neg())],
        }),
        meta: Meta::default(),
        location,
    }
}
