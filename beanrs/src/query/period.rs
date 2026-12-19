//! The period operators of `FROM`: `OPEN ON`, `CLOSE ON` and `CLEAR`.
//!
//! Each turns a list of entries into another list of entries, as described
//! in "The Double Entry Counting Method":
//!
//! * opening summarizes everything before a date into one transaction per
//!   account (flag `S`) against the opening balances account, after moving the
//!   income and expenses to the previous earnings account;
//! * closing drops everything from a date on;
//! * clearing moves the balances of income and expenses to the current
//!   earnings account (flag `T`).
//!
//! Conversions at a price (flag `C`) are recorded against the conversion
//! accounts so that the sum of all balances at cost stays zero.

use std::collections::BTreeMap;

use rust_decimal::Decimal;

use super::value::{Inventory, Position};
use crate::core::{
    sort_directives, Amount, Directive, Kind, Location, Meta, Options, Posting, Transaction,
};
use crate::syntax::{Account, Currency, Date, Flag};

/// Applies `OPEN ON`, then `CLOSE ON`, then `CLEAR`.
pub(crate) fn apply(
    mut entries: Vec<Directive>,
    options: &Options,
    open: Option<Date>,
    close: Option<Option<Date>>,
    clear: bool,
) -> Vec<Directive> {
    if let Some(date) = open {
        entries = open_on(entries, options, date);
    }
    let end = match close {
        Some(date) => {
            let date = date.unwrap_or_else(|| after_last(&entries));
            entries = close_on(entries, options, date);
            date
        }
        None => after_last(&entries),
    };
    if clear {
        entries = clear_on(entries, options, end);
    }
    entries
}

fn after_last(entries: &[Directive]) -> Date {
    entries
        .iter()
        .map(|e| e.date)
        .max()
        .and_then(|d| d.succ_opt())
        .unwrap_or_default()
}

fn equity(options: &Options, leaf: &str) -> Account {
    let name = format!("{}:{leaf}", options.root_names[2]);
    Account::parse(&name).unwrap_or_else(|| Account::parse("Equity:Unknown").expect("valid"))
}

fn is_income_statement(account: &Account, options: &Options) -> bool {
    let root = account.root();
    root == options.root_names[3] || root == options.root_names[4]
}

/// Balance of every account over the transactions given.
fn balances(entries: &[Directive]) -> BTreeMap<Account, Inventory> {
    let mut out: BTreeMap<Account, Inventory> = BTreeMap::new();
    for e in entries {
        if let Kind::Transaction(t) = &e.kind {
            for p in &t.postings {
                out.entry(p.account.clone())
                    .or_default()
                    .add(&Position::of(p));
            }
        }
    }
    out.retain(|_, inv| !inv.is_empty());
    out
}

fn posting(account: &Account, position: &Position) -> Posting {
    Posting {
        account: account.clone(),
        units: position.units.clone(),
        cost: position.cost.clone(),
        price: position.price.clone(),
        flag: None,
        meta: Meta::default(),
        location: Location::default(),
    }
}

fn plain(amount: Amount) -> Position {
    Position {
        units: amount,
        cost: None,
        price: None,
    }
}

fn transaction(date: Date, flag: char, narration: String, postings: Vec<Posting>) -> Directive {
    Directive {
        date,
        kind: Kind::Transaction(Transaction {
            flag: Flag::parse(flag).expect("valid flag"),
            payee: None,
            narration: Some(narration),
            tags: Vec::new(),
            links: Vec::new(),
            postings,
        }),
        meta: Meta::default(),
        location: Location::default(),
    }
}

fn day_before(date: Date) -> Date {
    date.pred_opt().unwrap_or(date)
}

/// A transaction that brings the sum of all balances at cost back to zero,
/// posting the difference to `account` at a zero price, or `None` when the
/// sum is already zero.
fn conversion(
    entries: &[Directive],
    options: &Options,
    account: &Account,
    date: Date,
) -> Option<Directive> {
    let mut total = Inventory::new();
    for inv in balances(entries).values() {
        total.add_inventory(&inv.map(Position::cost_amount));
    }
    if total.is_empty() {
        return None;
    }
    let currency = Currency::parse(&options.conversion_currency)
        .unwrap_or_else(|| Currency::parse("NOTHING").expect("valid"));
    let zero = Amount::new(Decimal::ZERO, currency);
    let postings = total
        .neg()
        .positions()
        .iter()
        .map(|p| {
            let mut posting = posting(account, p);
            posting.price = Some(zero.clone());
            posting
        })
        .collect();
    Some(transaction(
        date,
        'C',
        "Conversion for the period".to_owned(),
        postings,
    ))
}

fn open_on(entries: Vec<Directive>, options: &Options, date: Date) -> Vec<Directive> {
    let (mut before, after): (Vec<Directive>, Vec<Directive>) =
        entries.into_iter().partition(|e| e.date < date);
    let summary_date = day_before(date);
    let conversions = equity(options, &options.account_previous_conversions);
    if let Some(c) = conversion(&before, options, &conversions, summary_date) {
        before.push(c);
    }
    let earnings = equity(options, &options.account_previous_earnings);
    let opening = equity(options, &options.account_previous_balances);
    let mut accounts = balances(&before);
    let mut moved = Inventory::new();
    accounts.retain(|account, inv| {
        let income = is_income_statement(account, options);
        if income {
            moved.add_inventory(inv);
        }
        !income
    });
    if !moved.is_empty() {
        accounts.entry(earnings).or_default().add_inventory(&moved);
    }
    let mut out: Vec<Directive> = before
        .into_iter()
        .filter(|e| {
            !matches!(
                e.kind,
                Kind::Transaction(_)
                    | Kind::Balance { .. }
                    | Kind::Pad { .. }
                    | Kind::Note { .. }
                    | Kind::Document { .. }
            )
        })
        .collect();
    for (account, inv) in accounts.iter().filter(|(_, i)| !i.is_empty()) {
        let mut postings = Vec::new();
        for p in inv.positions() {
            postings.push(posting(account, p));
            postings.push(posting(&opening, &plain(p.cost_amount().neg())));
        }
        let text = format!("Opening balance for '{account}' (Summarization)");
        out.push(transaction(summary_date, 'S', text, postings));
    }
    out.extend(after);
    sort_directives(&mut out);
    out
}

fn close_on(entries: Vec<Directive>, options: &Options, date: Date) -> Vec<Directive> {
    let mut kept: Vec<Directive> = entries.into_iter().filter(|e| e.date < date).collect();
    let account = equity(options, &options.account_current_conversions);
    if let Some(c) = conversion(&kept, options, &account, day_before(date)) {
        kept.push(c);
        sort_directives(&mut kept);
    }
    kept
}

fn clear_on(mut entries: Vec<Directive>, options: &Options, end: Date) -> Vec<Directive> {
    let earnings = equity(options, &options.account_current_earnings);
    let date = day_before(end);
    for (account, inv) in balances(&entries) {
        if !is_income_statement(&account, options) {
            continue;
        }
        let mut postings = Vec::new();
        for p in inv.positions() {
            let mut back = p.clone();
            back.units = back.units.neg();
            postings.push(posting(&account, &back));
            postings.push(posting(&earnings, &plain(p.cost_amount())));
        }
        let text = format!("Transfer balance for '{account}' (Transfer balance)");
        entries.push(transaction(date, 'T', text, postings));
    }
    sort_directives(&mut entries);
    entries
}
