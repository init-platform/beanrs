//! Plugins that add directives.

use std::collections::{BTreeMap, BTreeSet};

use super::Plugin;
use crate::core::{sort_directives, Amount, Directive, Kind, Ledger, Meta};
use crate::syntax::{Account, Date};

/// `implicit_prices`: adds a `price` directive for every posting with a price
/// or a cost (the price wins when both are written).
#[derive(Debug, Clone, Copy, Default)]
pub struct ImplicitPrices;

impl Plugin for ImplicitPrices {
    fn run(&self, mut ledger: Ledger, _config: Option<&str>) -> Ledger {
        let mut seen = BTreeSet::new();
        let mut added = Vec::new();
        for d in &ledger.directives {
            let Kind::Transaction(t) = &d.kind else {
                continue;
            };
            for p in &t.postings {
                let price = p.price.clone().or_else(|| {
                    let cost = p.cost.as_ref()?;
                    Some(Amount::new(cost.number, cost.currency.clone()))
                });
                let Some(price) = price else { continue };
                let key = (
                    d.date,
                    p.units.currency.clone(),
                    price.currency.clone(),
                    price.number,
                );
                if seen.insert(key) {
                    added.push(Directive {
                        date: d.date,
                        kind: Kind::Price {
                            currency: p.units.currency.clone(),
                            amount: price,
                        },
                        meta: Meta::default(),
                        location: p.location,
                    });
                }
            }
        }
        ledger.directives.extend(added);
        sort_directives(&mut ledger.directives);
        ledger
    }
}

/// `auto_accounts`: opens every account that is used without an `open`,
/// on the date of its first use.
#[derive(Debug, Clone, Copy, Default)]
pub struct AutoAccounts;

impl Plugin for AutoAccounts {
    fn run(&self, mut ledger: Ledger, _config: Option<&str>) -> Ledger {
        let opened: BTreeSet<&Account> = ledger
            .directives
            .iter()
            .filter_map(|d| match &d.kind {
                Kind::Open { account, .. } => Some(account),
                _ => None,
            })
            .collect();
        let mut first_use: BTreeMap<Account, &Directive> = BTreeMap::new();
        for d in &ledger.directives {
            for account in used_accounts(d).into_iter().filter(|a| !opened.contains(a)) {
                first_use.entry(account.clone()).or_insert(d);
            }
        }
        let added: Vec<Directive> = first_use
            .into_iter()
            .map(|(account, d)| Directive {
                date: d.date,
                kind: Kind::Open {
                    account,
                    currencies: Vec::new(),
                    booking: None,
                },
                meta: Meta::default(),
                location: d.location,
            })
            .collect();
        ledger.directives.extend(added);
        sort_directives(&mut ledger.directives);
        ledger
    }
}

/// Accounts a directive uses (not counting `open`).
pub(super) fn used_accounts(d: &Directive) -> Vec<&Account> {
    match &d.kind {
        Kind::Transaction(t) => t.postings.iter().map(|p| &p.account).collect(),
        Kind::Balance { account, .. }
        | Kind::Note { account, .. }
        | Kind::Document { account, .. }
        | Kind::Close { account } => vec![account],
        Kind::Pad { account, source } => vec![account, source],
        _ => Vec::new(),
    }
}

/// `close_tree`: closing an account also closes its open sub-accounts.
#[derive(Debug, Clone, Copy, Default)]
pub struct CloseTree;

impl Plugin for CloseTree {
    fn run(&self, mut ledger: Ledger, _config: Option<&str>) -> Ledger {
        let mut opened = BTreeSet::new();
        let mut closed: BTreeMap<Account, Date> = BTreeMap::new();
        let mut closes: Vec<&Directive> = Vec::new();
        for d in &ledger.directives {
            match &d.kind {
                Kind::Open { account, .. } => {
                    opened.insert(account.clone());
                }
                Kind::Close { account } => {
                    closed.insert(account.clone(), d.date);
                    closes.push(d);
                }
                _ => {}
            }
        }
        let mut done: BTreeSet<Account> = BTreeSet::new();
        let added: Vec<Directive> = closes
            .iter()
            .flat_map(|d| {
                let Kind::Close { account: parent } = &d.kind else {
                    unreachable!()
                };
                opened
                    .iter()
                    .filter(|a| {
                        *a != parent && a.is_within(parent.as_str()) && !closed.contains_key(*a)
                    })
                    .filter(|a| done.insert((*a).clone()))
                    .map(|child| Directive {
                        date: d.date,
                        kind: Kind::Close {
                            account: child.clone(),
                        },
                        meta: Meta::default(),
                        location: d.location,
                    })
                    .collect::<Vec<_>>()
            })
            .collect();
        ledger.directives.extend(added);
        sort_directives(&mut ledger.directives);
        ledger
    }
}
