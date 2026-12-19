//! Account and commodity rules checked on the whole ledger.

use std::collections::HashMap;

use super::diagnostic::{Code, Diagnostic, Location};
use super::directive::{Directive, Kind};
use crate::syntax::{Account, Currency, Date};

#[derive(Default)]
struct Chart {
    open: HashMap<Account, (Date, Vec<Currency>)>,
    close: HashMap<Account, Date>,
}

/// Checks that accounts are opened once, used only while open, in allowed
/// currencies, closed once, and that commodities are declared once.
pub fn validate(directives: &[Directive]) -> Vec<Diagnostic> {
    let mut problems = Vec::new();
    let chart = chart(directives, &mut problems);
    for directive in directives {
        for (account, currency, location) in uses(directive) {
            problems.extend(check_use(
                &chart,
                account,
                currency,
                directive.date,
                location,
            ));
        }
    }
    problems.sort_by_key(|d| (d.location.file, d.location.span.start));
    problems
}

fn chart(directives: &[Directive], problems: &mut Vec<Diagnostic>) -> Chart {
    let mut chart = Chart::default();
    let mut commodities: HashMap<&Currency, ()> = HashMap::new();
    for d in directives {
        let problem = match &d.kind {
            Kind::Open {
                account,
                currencies,
                ..
            } => chart
                .open
                .insert(account.clone(), (d.date, currencies.clone()))
                .map(|_| (Code::DuplicateOpen, format!("{account} is opened twice"))),
            Kind::Close { account } => close(&mut chart, account, d.date),
            Kind::Commodity { currency } => commodities.insert(currency, ()).map(|_| {
                (
                    Code::DuplicateCommodity,
                    format!("commodity {currency} is declared twice"),
                )
            }),
            _ => None,
        };
        problems.extend(problem.map(|(code, message)| Diagnostic::new(code, message, d.location)));
    }
    chart
}

fn close(chart: &mut Chart, account: &Account, date: Date) -> Option<(Code, String)> {
    if !chart.open.contains_key(account) {
        return Some((
            Code::UnknownAccount,
            format!("{account} is closed but never opened"),
        ));
    }
    chart
        .close
        .insert(account.clone(), date)
        .map(|_| (Code::DuplicateClose, format!("{account} is closed twice")))
}

/// Accounts a directive uses, with the currency involved when there is one.
fn uses(d: &Directive) -> Vec<(&Account, Option<&Currency>, Location)> {
    match &d.kind {
        Kind::Transaction(t) => t
            .postings
            .iter()
            .map(|p| (&p.account, Some(&p.units.currency), p.location))
            .collect(),
        Kind::Balance {
            account, amount, ..
        } => vec![(account, Some(&amount.currency), d.location)],
        Kind::Pad { account, source } => {
            vec![(account, None, d.location), (source, None, d.location)]
        }
        Kind::Note { account, .. } | Kind::Document { account, .. } => {
            vec![(account, None, d.location)]
        }
        _ => Vec::new(),
    }
}

fn check_use(
    chart: &Chart,
    account: &Account,
    currency: Option<&Currency>,
    date: Date,
    location: Location,
) -> Option<Diagnostic> {
    let problem = |code, message: String| Some(Diagnostic::new(code, message, location));
    let Some((opened, allowed)) = chart.open.get(account) else {
        return problem(
            Code::UnknownAccount,
            format!("{account} is used but never opened"),
        );
    };
    if date < *opened {
        return problem(
            Code::UsedBeforeOpen,
            format!("{account} is used on {date}, before it opens on {opened}"),
        );
    }
    if let Some(closed) = chart.close.get(account).filter(|c| date >= **c) {
        return problem(
            Code::UsedAfterClose,
            format!("{account} is used on {date}, after it closes on {closed}"),
        );
    }
    match currency {
        Some(c) if !allowed.is_empty() && !allowed.contains(c) => {
            let list: Vec<&str> = allowed.iter().map(|c| c.as_str()).collect();
            problem(
                Code::DisallowedCurrency,
                format!("{account} allows only {}, not {c}", list.join(", ")),
            )
        }
        _ => None,
    }
}
