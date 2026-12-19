//! Built-in plugins and the plugin registry.

// Complexity limits are for library code; tests list many cases in a row.
#![allow(clippy::cognitive_complexity)]

mod common;

use std::path::Path;

use beanrs::core::{Code, Kind, Ledger};
use beanrs::plugins::{Plugin, Registry};
use beanrs::{load, load_with, MemorySource};

fn run(src: &str) -> Ledger {
    load(
        Path::new("/main.beancount"),
        &MemorySource::new().with("/main.beancount", src),
    )
}

fn codes(src: &str) -> Vec<Code> {
    run(src).diagnostics.iter().map(|d| d.code).collect()
}

fn prices(l: &Ledger) -> Vec<String> {
    l.directives
        .iter()
        .filter_map(|d| match &d.kind {
            Kind::Price { currency, amount } => Some(format!("{} {currency} {amount}", d.date)),
            _ => None,
        })
        .collect()
}

const ACCOUNTS: &str = "\
2014-01-01 open Assets:Invest
2014-01-01 open Assets:Cash
2014-01-01 open Income:Gains
";

#[test]
fn implicit_prices_adds_a_price_for_every_cost_and_price() {
    let src = format!(
        "plugin \"beancount.plugins.implicit_prices\"\n{ACCOUNTS}2014-05-23 *\n  Assets:Invest 10 MSFT {{43.40 USD}}\n  Assets:Cash -434.00 USD\n2014-06-01 *\n  Assets:Cash -100.00 USD @ 1.09 CAD\n  Assets:Cash 109.00 CAD\n"
    );
    let l = run(&src);
    assert_eq!(l.diagnostics, vec![]);
    assert_eq!(
        prices(&l),
        ["2014-05-23 MSFT 43.40 USD", "2014-06-01 USD 1.09 CAD"]
    );
}

#[test]
fn plugins_accept_short_names_and_report_unknown_ones() {
    let src = format!("plugin \"implicit_prices\"\nplugin \"acme.links\"\n{ACCOUNTS}");
    let l = run(&src);
    assert_eq!(
        l.diagnostics.iter().map(|d| d.code).collect::<Vec<_>>(),
        vec![Code::UnknownPlugin]
    );
    assert!(!l.has_errors(), "an unknown plugin is only a warning");
}

#[test]
fn auto_accounts_opens_accounts_on_first_use() {
    let src = "plugin \"auto_accounts\"\n2014-03-01 *\n  Assets:Cash -1 USD\n  Expenses:Food\n2014-03-02 *\n  Assets:Cash -1 USD\n  Expenses:Food\n";
    let l = run(src);
    assert_eq!(l.diagnostics, vec![]);
    let opens: Vec<String> = l
        .directives
        .iter()
        .filter_map(|d| match &d.kind {
            Kind::Open { account, .. } => Some(format!("{} {account}", d.date)),
            _ => None,
        })
        .collect();
    assert_eq!(
        opens,
        ["2014-03-01 Assets:Cash", "2014-03-01 Expenses:Food"]
    );
}

#[test]
fn close_tree_closes_sub_accounts() {
    let src = "plugin \"close_tree\"\n2014-01-01 open Assets:Bank\n2014-01-01 open Assets:Bank:Checking\n2014-01-01 open Assets:Bank:Savings\n2015-01-01 close Assets:Bank\n2015-01-01 *\n  Assets:Bank:Savings 1 USD\n  Assets:Bank:Checking -1 USD\n";
    assert_eq!(codes(src), vec![Code::UsedAfterClose, Code::UsedAfterClose]);
}

#[test]
fn noduplicates_reports_a_repeated_directive() {
    let txn = "2014-03-01 *\n  Assets:Cash -1 USD\n  Assets:Invest 1 USD\n";
    let src = format!("plugin \"noduplicates\"\n{ACCOUNTS}{txn}{txn}");
    assert_eq!(codes(&src), vec![Code::DuplicateEntry]);
}

#[test]
fn sellgains_checks_proceeds_against_prices() {
    let buy = "2015-04-01 *\n  Assets:Invest 12 HOOL {23.00 USD}\n  Assets:Cash\n";
    let ok = format!("plugin \"sellgains\"\n{ACCOUNTS}{buy}2015-05-15 *\n  Assets:Invest -12 HOOL {{23.00 USD}} @ 24.70 USD\n  Assets:Cash 296.40 USD\n  Income:Gains\n");
    assert_eq!(codes(&ok), vec![]);
    let bad = ok.replace("Assets:Cash 296.40 USD", "Assets:Cash 290.40 USD");
    assert_eq!(codes(&bad), vec![Code::SaleProceeds]);
}

#[test]
fn onecommodity_allows_a_single_commodity_per_account() {
    let src = format!("plugin \"onecommodity\"\n{ACCOUNTS}2014-01-01 open Assets:Wallet USD,EUR\n2014-03-01 *\n  Assets:Cash 1 USD\n  Assets:Cash 1 EUR\n  Assets:Wallet -1 USD\n  Assets:Wallet -1 EUR\n");
    assert_eq!(codes(&src), vec![Code::MultipleCommodities]);
}

#[test]
fn check_commodity_wants_every_currency_declared_once() {
    let src = format!("plugin \"check_commodity\"\n2000-01-01 commodity USD\n{ACCOUNTS}2014-03-01 *\n  Assets:Cash 1 EUR\n  Assets:Invest -1 EUR\n2014-03-02 price EUR 1.1 USD\n");
    let l = run(&src);
    assert_eq!(
        l.diagnostics.iter().map(|d| d.code).collect::<Vec<_>>(),
        vec![Code::UndeclaredCommodity]
    );
    assert!(l.diagnostics[0].message.contains("EUR"));
}

#[test]
fn leafonly_rejects_postings_to_parent_accounts() {
    let src = "plugin \"leafonly\"\n2014-01-01 open Assets:Bank\n2014-01-01 open Assets:Bank:Checking\n2014-03-01 *\n  Assets:Bank 1 USD\n  Assets:Bank:Checking -1 USD\n";
    assert_eq!(codes(src), vec![Code::PostingToParent]);
}

#[test]
fn nounused_warns_about_accounts_nobody_uses() {
    let src = "plugin \"nounused\"\n2014-01-01 open Assets:Idle\n2014-01-01 open Assets:Closed\n2014-02-01 close Assets:Closed\n";
    let l = run(src);
    assert_eq!(
        l.diagnostics.iter().map(|d| d.code).collect::<Vec<_>>(),
        vec![Code::UnusedAccount, Code::UnusedAccount]
    );
    assert!(!l.has_errors());
}

#[test]
fn unique_prices_rejects_two_prices_on_one_day() {
    let same = "plugin \"unique_prices\"\n2014-07-09 price HOOL 579.18 USD\n2014-07-09 price HOOL 579.18 USD\n";
    assert_eq!(codes(same), vec![]);
    let different = "plugin \"unique_prices\"\n2014-07-09 price HOOL 579.18 USD\n2014-07-09 price HOOL 580 USD\n";
    assert_eq!(codes(different), vec![Code::DuplicatePrice]);
}

#[test]
fn coherent_cost_rejects_mixing_cost_and_no_cost() {
    let src = format!("plugin \"coherent_cost\"\n{ACCOUNTS}2014-03-01 *\n  Assets:Invest 1 HOOL {{10 USD}}\n  Assets:Cash -10 USD\n2014-03-02 *\n  Assets:Invest 1 HOOL\n  Assets:Cash -1 HOOL\n");
    assert_eq!(
        codes(&src),
        vec![Code::IncoherentCost, Code::IncoherentCost]
    );
}

#[derive(Clone)]
struct Retitle;

impl Plugin for Retitle {
    fn run(&self, mut ledger: Ledger, config: Option<&str>) -> Ledger {
        ledger.options.title = config.map(str::to_owned);
        ledger
    }
}

#[test]
fn runs_your_own_plugins_with_their_configuration() {
    let mut registry = Registry::new();
    registry.register("mine.retitle", Retitle);
    assert_eq!(registry.names().collect::<Vec<_>>(), ["mine.retitle"]);
    let src = MemorySource::new().with("/m.beancount", "plugin \"mine.retitle\" \"New title\"\n");
    let l = load_with(Path::new("/m.beancount"), &src, &registry);
    assert_eq!(l.options.title.as_deref(), Some("New title"));
}

#[test]
fn the_builtin_registry_knows_both_name_forms() {
    let r = Registry::builtin();
    assert!(r.get("leafonly").is_some());
    assert!(r.get("beancount.plugins.leafonly").is_some());
    assert!(r.get("beancount.plugins.unrealized").is_none());
}
