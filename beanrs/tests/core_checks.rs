//! Pad, balance assertions, account rules and options.

// Complexity limits are for library code; tests list many cases in a row.
#![allow(clippy::cognitive_complexity)]

mod common;

use beanrs::core::{Code, Kind, PluginMode, Severity};
use beanrs::syntax::Booking;
use common::*;

#[test]
fn a_balance_assertion_checks_the_start_of_its_day() {
    let src = "2014-01-01 open Assets:Cash\n2014-01-01 open Income:Job\n2014-02-01 *\n  Assets:Cash 100.00 USD\n  Income:Job\n2014-02-01 balance Assets:Cash 0.00 USD\n2014-02-02 balance Assets:Cash 100.00 USD\n";
    clean(src);
}

#[test]
fn reports_a_failed_balance_assertion_with_the_difference() {
    let src = "2014-01-01 open Assets:Cash\n2014-12-26 balance Assets:Cash -3492.02 USD\n";
    let l = ledger(src);
    assert_eq!(l.diagnostics[0].code, Code::BalanceFailed);
    assert!(
        l.diagnostics[0].message.contains("-3492.02"),
        "{}",
        l.diagnostics[0].message
    );
}

#[test]
fn a_balance_tolerance_is_one_unit_of_the_last_digit() {
    let base = "2014-01-01 open Assets:F\n2014-01-01 open Equity:E\n2014-01-02 *\n  Assets:F 4.2715 RGAGX\n  Equity:E\n";
    clean(&format!("{base}2015-05-08 balance Assets:F 4.271 RGAGX\n"));
    clean(&format!("{base}2015-05-08 balance Assets:F 4.28 RGAGX\n"));
    let l = ledger(&format!("{base}2015-05-08 balance Assets:F 4.2725 RGAGX\n"));
    assert_eq!(l.diagnostics.len(), 1);
}

#[test]
fn an_explicit_tolerance_wins() {
    let base = "2014-01-01 open Assets:F\n2014-01-01 open Equity:E\n2014-01-02 *\n  Assets:F 319.030 RGAGX\n  Equity:E\n";
    clean(&format!(
        "{base}2015-05-08 balance Assets:F 319.020 ~ 0.01 RGAGX\n"
    ));
    assert_eq!(
        codes(&format!(
            "{base}2015-05-08 balance Assets:F 319.020 ~ 0.002 RGAGX\n"
        )),
        vec![Code::BalanceFailed]
    );
}

#[test]
fn a_balance_covers_sub_accounts_and_one_currency_only() {
    let src = "\
2014-01-01 open Assets:Investing
2014-01-01 open Assets:Investing:Apple
2014-01-01 open Assets:Investing:Amazon
2014-01-01 open Equity:Opening-Balances
2014-06-01 *
  Assets:Investing:Apple 5 AAPL {578.23 USD}
  Assets:Investing:Amazon 5 AMZN {346.20 USD}
  Equity:Opening-Balances
2014-07-13 balance Assets:Investing 5 AAPL
2014-07-13 balance Assets:Investing 5 AMZN
2014-07-13 balance Assets:Investing:Apple 0 AMZN
";
    clean(src);
}

#[test]
fn lots_are_aggregated_for_a_balance() {
    let src = "2014-01-01 open Assets:I\n2014-01-01 open Equity:E\n2014-02-01 *\n  Assets:I 5 HOOL {500 USD}\n  Assets:I 6 HOOL {510 USD}\n  Equity:E\n2014-08-09 balance Assets:I 11 HOOL\n";
    clean(src);
}

#[test]
fn pad_inserts_a_transaction_after_itself() {
    let src = "\
2002-01-17 open Assets:Checking
2002-01-17 open Equity:Opening-Balances
2002-01-17 pad Assets:Checking Equity:Opening-Balances
2014-07-09 balance Assets:Checking 987.34 USD
";
    let l = clean(src);
    let kinds = directive_kinds(&l);
    assert!(matches!(kinds[2], Kind::Pad { .. }));
    let Kind::Transaction(t) = kinds[3] else {
        panic!("expected the padding transaction")
    };
    assert_eq!(t.flag.as_char(), 'P');
    assert_eq!(l.directives[3].date.to_string(), "2002-01-17");
    assert_eq!(units(&t.postings[0]), "987.34 USD");
    assert_eq!(units(&t.postings[1]), "-987.34 USD");
}

#[test]
fn pad_between_assertions_fills_the_difference() {
    let src = "\
2014-01-01 open Assets:Checking
2014-01-01 open Equity:Opening-Balances
2014-01-01 pad Assets:Checking Equity:Opening-Balances
2014-07-09 balance Assets:Checking 987.34 USD
2014-08-08 pad Assets:Checking Equity:Opening-Balances
2014-08-09 balance Assets:Checking 1137.23 USD
";
    let l = clean(src);
    assert_eq!(units(&txns(&l)[1].postings[0]), "149.89 USD");
}

#[test]
fn pad_fills_each_asserted_currency() {
    let src = "\
2002-01-17 open Assets:Cash
2002-01-17 open Equity:Opening-Balances
2002-01-17 pad Assets:Cash Equity:Opening-Balances
2014-07-09 balance Assets:Cash 987.34 USD
2014-07-09 balance Assets:Cash 236.24 CAD
";
    let l = clean(src);
    assert_eq!(txns(&l).len(), 2);
}

#[test]
fn an_unused_pad_is_an_error() {
    let src = "\
2014-01-01 open Assets:Checking
2014-01-01 open Equity:Opening-Balances
2014-02-01 pad Assets:Checking Equity:Opening-Balances
2014-06-01 *
  Assets:Checking 212.00 USD
  Equity:Opening-Balances
2014-07-09 balance Assets:Checking 212.00 USD
";
    assert_eq!(codes(src), vec![Code::UnusedPad]);
}

#[test]
fn a_second_pad_replaces_an_unused_first_one() {
    let src = "\
2002-01-17 open Assets:Cash
2002-01-17 open Equity:Opening-Balances
2002-02-01 pad Assets:Cash Equity:Opening-Balances
2002-03-01 pad Assets:Cash Equity:Opening-Balances
2014-04-19 balance Assets:Cash 987.34 USD
";
    assert_eq!(codes(src), vec![Code::UnusedPad]);
}

#[test]
fn accounts_must_be_open_when_used() {
    let src = "2014-05-05 *\n  Liabilities:Card -37.45 USD\n  Expenses:Restaurant\n2014-05-01 open Liabilities:Card USD\n1990-01-01 open Expenses:Restaurant\n";
    clean(src);
    let src = "2014-05-05 *\n  Liabilities:Card -37.45 USD\n  Expenses:Restaurant\n2014-05-06 open Liabilities:Card\n";
    assert_eq!(codes(src), vec![Code::UsedBeforeOpen, Code::UnknownAccount]);
}

#[test]
fn a_closed_account_cannot_be_used_on_or_after_its_close_date() {
    let base = "2014-02-03 open Assets:Bank\n2014-02-03 open Assets:Cash\n2014-02-03 *\n  Assets:Bank 100 USD\n  Assets:Cash -100 USD\n";
    clean(&format!("{base}2014-02-04 close Assets:Bank\n"));
    let late = format!("{base}2014-02-03 close Assets:Bank\n");
    assert_eq!(codes(&late), vec![Code::UsedAfterClose]);
}

#[test]
fn checks_currency_constraints() {
    let src = "2014-01-01 open Assets:A USD,EUR\n2014-01-01 open Assets:B\n2014-02-01 *\n  Assets:A 1 CAD\n  Assets:B -1 CAD\n";
    assert_eq!(codes(src), vec![Code::DisallowedCurrency]);
}

#[test]
fn reports_duplicates() {
    let src = "2014-01-01 open Assets:A\n2014-01-02 open Assets:A\n2014-01-03 close Assets:A\n2014-01-04 close Assets:A\n2014-01-05 close Assets:B\n1867-07-01 commodity CAD\n1867-07-01 commodity CAD\n";
    let mut found = codes(src);
    found.sort_by_key(|c| c.as_str());
    let mut expected = vec![
        Code::DuplicateOpen,
        Code::DuplicateClose,
        Code::UnknownAccount,
        Code::DuplicateCommodity,
    ];
    expected.sort_by_key(|c| c.as_str());
    assert_eq!(found, expected);
}

#[test]
fn notes_documents_and_pads_need_open_accounts() {
    let src = "2014-01-01 note Assets:X \"n\"\n2014-01-01 document Assets:Y \"d.pdf\"\n";
    assert_eq!(codes(src), vec![Code::UnknownAccount, Code::UnknownAccount]);
}

#[test]
fn renamed_roots_change_what_a_valid_account_is() {
    let src = "option \"name_income\" \"Revenue\"\n2014-01-01 open Revenue:Job\n2014-01-01 open Income:Job\n";
    assert_eq!(codes(src), vec![Code::InvalidAccountRoot]);
}

#[test]
fn reads_the_documented_options() {
    let src = "\
option \"title\" \"Ed's Ledger\"
option \"operating_currency\" \"USD\"
option \"operating_currency\" \"CAD\"
option \"inferred_tolerance_default\" \"*:0.001\"
option \"inferred_tolerance_default\" \"USD:0.003\"
option \"inferred_tolerance_multiplier\" \"0.6\"
option \"infer_tolerance_from_cost\" \"TRUE\"
option \"documents\" \"/stmts\"
option \"plugin_processing_mode\" \"raw\"
option \"booking_method\" \"FIFO\"
option \"render_commas\" \"FALSE\"
option \"display_precision\" \"USD:0.01\"
option \"long_string_maxlines\" \"10\"
option \"account_rounding\" \"Rounding\"
option \"conversion_currency\" \"NOTHING\"
option \"account_previous_balances\" \"Opening\"
option \"account_previous_earnings\" \"Earnings:Previous\"
option \"account_previous_conversions\" \"Conversions:Previous\"
option \"account_current_earnings\" \"Earnings:Current\"
option \"account_current_conversions\" \"Conversions:Current\"
option \"experiment_explicit_tolerances\" \"TRUE\"
option \"use_legacy_fixed_tolerances\" \"FALSE\"
";
    let o = clean(src).options;
    assert_eq!(o.title.as_deref(), Some("Ed's Ledger"));
    assert_eq!(o.operating_currencies.len(), 2);
    let usd = beanrs::syntax::Currency::parse("USD").unwrap();
    let eur = beanrs::syntax::Currency::parse("EUR").unwrap();
    assert_eq!(o.default_tolerance(&usd), dec("0.003"));
    assert_eq!(o.default_tolerance(&eur), dec("0.001"));
    assert_eq!(o.tolerance_multiplier, dec("0.6"));
    assert!(o.infer_tolerance_from_cost);
    assert_eq!(o.plugin_mode, PluginMode::Raw);
    assert_eq!(o.booking, Booking::Fifo);
    assert_eq!(o.long_string_maxlines, 10);
    assert_eq!(o.rounding_account().unwrap().as_str(), "Equity:Rounding");
    assert_eq!(o.opening_balances_account(), "Equity:Opening");
}

#[test]
fn warns_about_unknown_and_deprecated_options_and_rejects_bad_values() {
    let l = ledger("option \"frobnicate\" \"1\"\noption \"default_tolerance\" \"USD:0.01\"\noption \"tolerance\" \"0.1\"\noption \"render_commas\" \"maybe\"\noption \"name_assets\" \"lower\"\n");
    let found: Vec<(Code, Severity)> = l
        .diagnostics
        .iter()
        .map(|d| (d.code, d.severity()))
        .collect();
    assert_eq!(
        found,
        vec![
            (Code::UnknownOption, Severity::Warning),
            (Code::DeprecatedOption, Severity::Warning),
            (Code::DeprecatedOption, Severity::Warning),
            (Code::InvalidOption, Severity::Error),
            (Code::InvalidOption, Severity::Error),
        ]
    );
    assert!(l.has_errors());
    let usd = beanrs::syntax::Currency::parse("USD").unwrap();
    assert_eq!(l.options.default_tolerance(&usd), dec("0.01"));
}

#[test]
fn legacy_tolerances_are_fixed() {
    let src = "option \"use_legacy_fixed_tolerances\" \"TRUE\"\n2014-01-01 open Assets:A\n2014-01-01 open Assets:B\n2014-01-02 *\n  Assets:A 1 USD\n  Assets:B -1.004 USD\n2014-01-03 balance Assets:A 1.01 USD\n";
    clean(src);
}

#[test]
fn infers_wider_tolerance_from_cost_when_asked() {
    let body = "2014-01-01 open Assets:I\n2014-01-01 open Assets:C\n2014-01-02 *\n  Assets:I 2.345 RGAGX {45.00 USD}\n  Assets:C -105.51 USD\n";
    assert_eq!(codes(body), vec![Code::Unbalanced]);
    clean(&format!(
        "option \"infer_tolerance_from_cost\" \"TRUE\"\n{body}"
    ));
}

#[test]
fn syntax_problems_come_through_with_their_file() {
    let l = ledger("2014-01-01 open Assets:cash\n");
    assert_eq!(l.diagnostics[0].code.as_str(), "syntax/invalid-account");
    assert_eq!(l.files, ["main.beancount"]);
}

#[test]
fn keeps_every_directive_kind() {
    let src = "\
2014-01-01 open Assets:A
2014-01-01 commodity HOOL
  name: \"Hooli\"
  since: 2014-01-01
  amount: 1.5 USD
2014-07-09 price HOOL 579.18 USD
2014-07-09 event \"location\" \"Paris\"
2014-07-09 query \"q\" \"SELECT 1\"
2014-07-09 custom \"budget\" Assets:A 1.5 USD 3 \"x\" TRUE 2014-01-01
2014-07-09 note Assets:A \"n\"
2014-07-09 document Assets:A \"d.pdf\"
";
    let l = clean(src);
    assert_eq!(l.directives.len(), 8);
    let meta = &l
        .directives
        .iter()
        .find(|d| matches!(d.kind, Kind::Commodity { .. }))
        .unwrap()
        .meta;
    assert_eq!(meta.get_str("name"), Some("Hooli"));
    assert!(meta.get("amount").is_some());
    assert_eq!(meta.get_str("since"), None);
}

#[test]
fn every_core_code_has_a_unique_stable_name() {
    let all = [
        Code::UnknownOption,
        Code::InvalidOption,
        Code::DeprecatedOption,
        Code::InvalidAccountRoot,
        Code::InvalidNumber,
        Code::UnbalancedTagStack,
        Code::Unbalanced,
        Code::CannotInterpolate,
        Code::MissingCurrency,
        Code::NegativeCost,
        Code::NoMatchingLot,
        Code::AmbiguousMatch,
        Code::NotEnoughUnits,
        Code::NegativeAtCost,
        Code::BalanceFailed,
        Code::UnusedPad,
        Code::UnknownAccount,
        Code::UsedBeforeOpen,
        Code::UsedAfterClose,
        Code::DuplicateOpen,
        Code::DuplicateClose,
        Code::DuplicateCommodity,
        Code::DisallowedCurrency,
        Code::Syntax(beanrs::syntax::Code::InvalidDate),
    ];
    let names: std::collections::HashSet<&str> = all.iter().map(|c| c.as_str()).collect();
    assert_eq!(names.len(), all.len());
}
