//! Helpers shared by the integration tests.
#![allow(dead_code)]

use beanrs::core::{self, Code, Directive, Kind, Ledger, Posting, SourceFile, Transaction};
use beanrs::syntax::parse;
use rust_decimal::Decimal;

/// Processes one journal text without plugins.
pub fn ledger(src: &str) -> Ledger {
    let file = SourceFile {
        name: "main.beancount".into(),
        syntax: parse(src),
    };
    core::process(&[file])
}

/// The codes of all problems.
pub fn codes(src: &str) -> Vec<Code> {
    ledger(src).diagnostics.iter().map(|d| d.code).collect()
}

/// Processes a journal that must have no problems.
pub fn clean(src: &str) -> Ledger {
    let l = ledger(src);
    assert_eq!(l.diagnostics, vec![], "unexpected problems");
    l
}

pub fn dec(text: &str) -> Decimal {
    text.parse().unwrap()
}

/// The transactions, in ledger order.
pub fn txns(l: &Ledger) -> Vec<&Transaction> {
    l.directives
        .iter()
        .filter_map(|d| match &d.kind {
            Kind::Transaction(t) => Some(t),
            _ => None,
        })
        .collect()
}

/// The postings of the last transaction.
pub fn last_postings(l: &Ledger) -> Vec<&Posting> {
    txns(l).last().unwrap().postings.iter().collect()
}

/// `number currency` of a posting's units.
pub fn units(p: &Posting) -> String {
    format!("{} {}", p.units.number, p.units.currency)
}

pub fn directive_kinds(l: &Ledger) -> Vec<&Kind> {
    l.directives.iter().map(|d: &Directive| &d.kind).collect()
}
