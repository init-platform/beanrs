//! Plugins that only check the ledger and report problems.

use std::collections::{BTreeMap, BTreeSet};

use rust_decimal::Decimal;

use super::transforms::used_accounts;
use super::Plugin;
use crate::core::{
    Code, Diagnostic, Directive, Kind, Ledger, Location, Posting, Tolerances, Transaction,
};
use crate::syntax::{Account, Currency};

fn report(mut ledger: Ledger, found: impl IntoIterator<Item = (Code, String, Location)>) -> Ledger {
    let found = found.into_iter().map(|(c, m, l)| Diagnostic::new(c, m, l));
    ledger.diagnostics.extend(found);
    ledger
}

fn transactions(ledger: &Ledger) -> impl Iterator<Item = (&Directive, &Transaction)> {
    ledger.directives.iter().filter_map(|d| match &d.kind {
        Kind::Transaction(t) => Some((d, t)),
        _ => None,
    })
}

/// `noduplicates`: two directives that are the same apart from metadata and
/// position are an error.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoDuplicates;

/// What makes a directive itself: everything but metadata and positions.
fn identity(d: &Directive) -> String {
    let kind = match &d.kind {
        Kind::Transaction(t) => {
            let postings: Vec<Posting> = t
                .postings
                .iter()
                .map(|p| Posting {
                    meta: Default::default(),
                    location: Location::default(),
                    ..p.clone()
                })
                .collect();
            Kind::Transaction(Transaction {
                postings,
                ..t.clone()
            })
        }
        other => other.clone(),
    };
    format!("{} {kind:?}", d.date)
}

impl Plugin for NoDuplicates {
    fn run(&self, ledger: Ledger, _config: Option<&str>) -> Ledger {
        let mut seen = BTreeSet::new();
        let found: Vec<_> = ledger
            .directives
            .iter()
            .filter(|d| !seen.insert(identity(d)))
            .map(|d| {
                (
                    Code::DuplicateEntry,
                    format!("duplicate of an earlier directive on {}", d.date),
                    d.location,
                )
            })
            .collect();
        report(ledger, found)
    }
}

/// `sellgains`: in a sale, the proceeds at the written prices must match the
/// other postings, leaving out postings to income accounts.
#[derive(Debug, Clone, Copy, Default)]
pub struct SellGains;

fn sale_residual(t: &Transaction, income: &str) -> BTreeMap<Currency, Decimal> {
    let mut sums: BTreeMap<Currency, Decimal> = BTreeMap::new();
    for p in &t.postings {
        let amount = match (&p.cost, &p.price) {
            (Some(_), Some(price)) => Some((price.currency.clone(), p.units.number * price.number)),
            (Some(_), None) => None,
            _ if p.account.root() == income => None,
            _ => Some((p.weight().currency, p.weight().number)),
        };
        if let Some((c, n)) = amount {
            *sums.entry(c).or_default() += n;
        }
    }
    sums
}

impl Plugin for SellGains {
    fn run(&self, ledger: Ledger, _config: Option<&str>) -> Ledger {
        let income = ledger.options.root_names[3].clone();
        let mut found = Vec::new();
        for (d, t) in transactions(&ledger) {
            let is_sale = t.postings.iter().any(|p| {
                p.cost.is_some() && p.price.is_some() && p.units.number.is_sign_negative()
            });
            if !is_sale {
                continue;
            }
            let written = t
                .postings
                .iter()
                .map(|p| (&p.units.currency, p.units.number));
            let tolerances = Tolerances::infer(written, std::iter::empty(), &ledger.options);
            let off: Vec<String> = sale_residual(t, &income)
                .into_iter()
                .filter(|(c, n)| n.abs() > tolerances.get(c, &ledger.options))
                .map(|(c, n)| format!("{n} {c}"))
                .collect();
            if !off.is_empty() {
                let message = format!("sale proceeds do not match the prices: {}", off.join(", "));
                found.push((Code::SaleProceeds, message, d.location));
            }
        }
        report(ledger, found)
    }
}

/// `onecommodity`: an account holds a single commodity, unless its `open`
/// lists several currencies.
#[derive(Debug, Clone, Copy, Default)]
pub struct OneCommodity;

impl Plugin for OneCommodity {
    fn run(&self, ledger: Ledger, _config: Option<&str>) -> Ledger {
        let mut allowed_many = BTreeSet::new();
        let mut seen: BTreeMap<&Account, (BTreeSet<&Currency>, Location)> = BTreeMap::new();
        for d in &ledger.directives {
            match &d.kind {
                Kind::Open {
                    account,
                    currencies,
                    ..
                } if currencies.len() > 1 => {
                    allowed_many.insert(account);
                }
                Kind::Transaction(t) => {
                    for p in &t.postings {
                        let slot = seen
                            .entry(&p.account)
                            .or_insert_with(|| (BTreeSet::new(), p.location));
                        slot.0.insert(&p.units.currency);
                    }
                }
                _ => {}
            }
        }
        let found: Vec<_> = seen
            .into_iter()
            .filter(|(a, (cs, _))| cs.len() > 1 && !allowed_many.contains(a))
            .map(|(a, (cs, loc))| {
                let list: Vec<&str> = cs.iter().map(|c| c.as_str()).collect();
                (
                    Code::MultipleCommodities,
                    format!("{a} holds several commodities: {}", list.join(", ")),
                    loc,
                )
            })
            .collect();
        report(ledger, found)
    }
}

/// Every currency a directive uses, with where.
fn currencies(d: &Directive) -> Vec<(&Currency, Location)> {
    match &d.kind {
        Kind::Transaction(t) => t
            .postings
            .iter()
            .flat_map(|p| {
                let cost = p.cost.as_ref().map(|c| &c.currency);
                let price = p.price.as_ref().map(|a| &a.currency);
                std::iter::once(&p.units.currency)
                    .chain(cost)
                    .chain(price)
                    .map(move |c| (c, p.location))
            })
            .collect(),
        Kind::Balance { amount, .. } => vec![(&amount.currency, d.location)],
        Kind::Price { currency, amount } => {
            vec![(currency, d.location), (&amount.currency, d.location)]
        }
        Kind::Open { currencies, .. } => currencies.iter().map(|c| (c, d.location)).collect(),
        _ => Vec::new(),
    }
}

/// `check_commodity`: every currency used has a `commodity` directive.
#[derive(Debug, Clone, Copy, Default)]
pub struct CheckCommodity;

impl Plugin for CheckCommodity {
    fn run(&self, ledger: Ledger, _config: Option<&str>) -> Ledger {
        let declared: BTreeSet<&Currency> = ledger
            .directives
            .iter()
            .filter_map(|d| match &d.kind {
                Kind::Commodity { currency } => Some(currency),
                _ => None,
            })
            .collect();
        let mut reported = BTreeSet::new();
        let found: Vec<_> = ledger
            .directives
            .iter()
            .flat_map(currencies)
            .filter(|(c, _)| !declared.contains(c) && reported.insert(*c))
            .map(|(c, loc)| {
                (
                    Code::UndeclaredCommodity,
                    format!("commodity {c} is used but not declared"),
                    loc,
                )
            })
            .collect();
        report(ledger, found)
    }
}

/// `leafonly`: postings go only to accounts without sub-accounts.
#[derive(Debug, Clone, Copy, Default)]
pub struct LeafOnly;

impl Plugin for LeafOnly {
    fn run(&self, ledger: Ledger, _config: Option<&str>) -> Ledger {
        let all: BTreeSet<&Account> = ledger
            .directives
            .iter()
            .flat_map(used_accounts)
            .chain(opened(&ledger))
            .collect();
        let parents: BTreeSet<Account> = all.iter().filter_map(|a| a.parent()).collect();
        let found: Vec<_> = transactions(&ledger)
            .flat_map(|(_, t)| &t.postings)
            .filter(|p| parents.contains(&p.account))
            .map(|p| {
                (
                    Code::PostingToParent,
                    format!("{} has sub-accounts; post to one of them", p.account),
                    p.location,
                )
            })
            .collect();
        report(ledger, found)
    }
}

fn opened(ledger: &Ledger) -> impl Iterator<Item = &Account> {
    ledger.directives.iter().filter_map(|d| match &d.kind {
        Kind::Open { account, .. } => Some(account),
        _ => None,
    })
}

/// `nounused`: an opened account that nothing else uses gets a warning.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoUnused;

impl Plugin for NoUnused {
    fn run(&self, ledger: Ledger, _config: Option<&str>) -> Ledger {
        let used: BTreeSet<&Account> = ledger
            .directives
            .iter()
            .filter(|d| !matches!(d.kind, Kind::Close { .. }))
            .flat_map(used_accounts)
            .collect();
        let found: Vec<_> = ledger
            .directives
            .iter()
            .filter_map(|d| match &d.kind {
                Kind::Open { account, .. } if !used.contains(account) => Some((
                    Code::UnusedAccount,
                    format!("{account} is opened but never used"),
                    d.location,
                )),
                _ => None,
            })
            .collect();
        report(ledger, found)
    }
}

/// `unique_prices`: at most one price per commodity pair per day.
#[derive(Debug, Clone, Copy, Default)]
pub struct UniquePrices;

impl Plugin for UniquePrices {
    fn run(&self, ledger: Ledger, _config: Option<&str>) -> Ledger {
        let mut seen = BTreeMap::new();
        let mut found = Vec::new();
        for d in &ledger.directives {
            let Kind::Price { currency, amount } = &d.kind else {
                continue;
            };
            let key = (d.date, currency, &amount.currency);
            match seen.insert(key, amount.number) {
                Some(before) if before != amount.number => {
                    let message = format!(
                        "two prices of {currency} in {} on {}: {before} and {}",
                        amount.currency, d.date, amount.number
                    );
                    found.push((Code::DuplicatePrice, message, d.location));
                }
                _ => {}
            }
        }
        report(ledger, found)
    }
}

/// `coherent_cost`: a currency is either always held at cost or never.
#[derive(Debug, Clone, Copy, Default)]
pub struct CoherentCost;

impl Plugin for CoherentCost {
    fn run(&self, ledger: Ledger, _config: Option<&str>) -> Ledger {
        let mut with_cost: BTreeMap<&Currency, bool> = BTreeMap::new();
        let mut found = Vec::new();
        for p in transactions(&ledger).flat_map(|(_, t)| &t.postings) {
            let first = *with_cost
                .entry(&p.units.currency)
                .or_insert(p.cost.is_some());
            if first != p.cost.is_some() {
                let message = format!("{} is held both at cost and without cost", p.units.currency);
                found.push((Code::IncoherentCost, message, p.location));
            }
        }
        report(ledger, found)
    }
}
