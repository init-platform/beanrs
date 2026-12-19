//! Balancing, interpolation, tolerances and lots, from the format documentation.

// Complexity limits are for library code; tests list many cases in a row.
#![allow(clippy::cognitive_complexity)]

mod common;

use beanrs::core::Code;
use common::*;

const OPEN: &str = "\
1990-01-01 open Assets:Cash
1990-01-01 open Assets:Bank
1990-01-01 open Assets:Invest
1990-01-01 open Assets:Invest:Cash
1990-01-01 open Expenses:Food
1990-01-01 open Expenses:Fees
1990-01-01 open Income:Gains
1990-01-01 open Income:Salary
1990-01-01 open Liabilities:Card
1990-01-01 open Equity:Opening-Balances
";

fn with_open(body: &str) -> String {
    format!("{OPEN}{body}")
}

#[test]
fn fills_the_missing_amount_with_the_residual() {
    let l = clean(&with_open(
        "2012-11-03 * \"Pay card\"\n  Assets:Bank -400.00 USD\n  Liabilities:Card\n",
    ));
    assert_eq!(units(last_postings(&l)[1]), "400.00 USD");
}

#[test]
fn fills_one_posting_per_currency_left_over() {
    let l = clean(&with_open(
        "2014-07-12 * \"Gift\"\n  Income:Salary -117.00 ILS\n  Income:Salary -3000.00 INR\n  Income:Salary -800.00 JPY\n  Assets:Cash\n",
    ));
    let filled: Vec<String> = last_postings(&l)[3..].iter().map(|p| units(p)).collect();
    assert_eq!(filled, ["117.00 ILS", "3000.00 INR", "800.00 JPY"]);
}

#[test]
fn weighs_a_price_conversion_by_the_price() {
    clean(&with_open(
        "2012-11-03 *\n  Assets:Bank -400.00 USD @ 1.09 CAD\n  Assets:Cash 436.00 CAD\n",
    ));
    clean(&with_open(
        "2012-11-03 *\n  Assets:Bank -400.00 USD @@ 436.01 CAD\n  Assets:Cash 436.01 CAD\n",
    ));
}

#[test]
fn a_total_price_weighs_exactly_its_total() {
    clean(&with_open(
        "2014-01-01 *\n  Assets:Cash 9000 JPY @@ 7600 CAD\n  Expenses:Fees 150 CAD\n  Assets:Bank -7750 CAD\n",
    ));
    let l = clean(&with_open(
        "2014-01-01 *\n  Assets:Cash -9000 JPY @@ 7600 CAD\n  Assets:Bank\n",
    ));
    assert_eq!(units(last_postings(&l)[1]), "7600 CAD");
}

#[test]
fn reports_a_transaction_that_does_not_balance() {
    let src = with_open("2014-01-01 *\n  Assets:Bank -400.00 USD\n  Assets:Cash 399.00 USD\n");
    let l = ledger(&src);
    assert_eq!(l.diagnostics.len(), 1);
    assert_eq!(l.diagnostics[0].code, Code::Unbalanced);
    assert!(l.diagnostics[0].message.contains("-1.00 USD"));
    assert_eq!(txns(&l).len(), 1, "the transaction is kept as written");
}

#[test]
fn infers_tolerance_from_the_written_units() {
    // 10.22626 × 37.61 = 384.6096386; residual 0.0003614 < 0.005
    clean(&with_open(
        "2013-04-03 *\n  Assets:Invest 10.22626 RGAGX {37.61 USD}\n  Assets:Bank -384.61 USD\n",
    ));
}

#[test]
fn integer_amounts_give_no_tolerance() {
    let src = with_open(
        "2013-04-03 *\n  Assets:Invest 10.21005 RGAGX {37.61 USD}\n  Assets:Bank -384 USD\n",
    );
    assert_eq!(codes(&src), vec![Code::Unbalanced]);
}

#[test]
fn the_default_tolerance_option_applies_when_nothing_is_inferred() {
    let src = format!(
        "option \"inferred_tolerance_default\" \"USD:0.01\"\n{}",
        with_open(
            "2013-04-03 *\n  Assets:Invest 10.21005 RGAGX {37.61 USD}\n  Assets:Bank -384 USD\n"
        )
    );
    clean(&src);
}

#[test]
fn the_coarsest_written_precision_wins() {
    clean(&with_open(
        "1999-08-01 *\n  Assets:Invest 81 HOOL {26.3125 USD}\n  Assets:Cash\n1999-08-20 *\n  Assets:Invest -81 HOOL {26.3125 USD}\n  Assets:Bank 2141.36 USD\n  Expenses:Fees 0.08 USD\n  Income:Gains -10.125 USD\n",
    ));
}

#[test]
fn costs_and_prices_do_not_set_tolerances() {
    // The price 1.23 would allow 0.005 USD; only -1.234 counts, allowing 0.0005.
    let src = with_open("2014-01-01 *\n  Assets:Bank 1 EUR @ 1.23 USD\n  Assets:Cash -1.234 USD\n");
    assert_eq!(codes(&src), vec![Code::Unbalanced]);
}

#[test]
fn rounds_a_filled_amount_to_the_written_precision() {
    let l = clean(&with_open(
        "2014-05-06 *\n  Assets:Invest 4.27 RGAGX {53.21 USD}\n  Expenses:Fees 9.95 USD\n  Assets:Bank\n",
    ));
    assert_eq!(units(last_postings(&l)[2]), "-237.16 USD");
}

#[test]
fn keeps_full_precision_when_nothing_tells_otherwise() {
    let l = clean(&with_open(
        "2014-05-06 *\n  Assets:Invest 4.27 RGAGX {53.21 USD}\n  Assets:Bank\n",
    ));
    assert_eq!(units(last_postings(&l)[1]), "-227.2067 USD");
}

#[test]
fn rounds_a_filled_amount_to_the_default_tolerance() {
    let src = format!(
        "option \"inferred_tolerance_default\" \"USD:0.001\"\n{}",
        with_open("2014-05-06 *\n  Assets:Invest 4.27 RGAGX {53.21 USD}\n  Assets:Bank\n")
    );
    assert_eq!(units(last_postings(&clean(&src))[1]), "-227.207 USD");
}

#[test]
fn posts_rounding_residuals_to_the_rounding_account() {
    let src = format!(
        "option \"account_rounding\" \"Equity:RoundingError\"\n1990-01-01 open Equity:RoundingError\n{}",
        with_open("2013-02-23 *\n  Assets:Invest 1.245 RGAGX {43.23 USD}\n  Assets:Cash -53.82 USD\n")
    );
    let l = clean(&src);
    assert_eq!(units(last_postings(&l)[2]), "-0.00135 USD");
}

#[test]
fn computes_a_capital_gain_from_the_cost() {
    let l = clean(&with_open(
        "2014-02-11 *\n  Assets:Invest 10 IVV {183.07 USD}\n  Assets:Cash\n2014-07-11 *\n  Assets:Invest -10 IVV {183.07 USD} @ 197.90 USD\n  Assets:Cash 1979.00 USD\n  Income:Gains\n",
    ));
    assert_eq!(units(last_postings(&l)[2]), "-148.30 USD");
    assert_eq!(
        last_postings(&l)[0].price.as_ref().unwrap().number,
        dec("197.90")
    );
}

#[test]
fn allows_only_one_missing_number() {
    let src = with_open("2014-01-01 *\n  Assets:Bank -1 USD\n  Assets:Cash\n  Expenses:Food\n");
    assert_eq!(codes(&src), vec![Code::CannotInterpolate]);
}

#[test]
fn fills_a_missing_number_of_a_known_currency_and_of_a_price() {
    let l = clean(&with_open(
        "2014-01-01 *\n  Assets:Bank -10.00 USD\n  Assets:Cash USD\n",
    ));
    assert_eq!(units(last_postings(&l)[1]), "10.00 USD");
    let l = clean(&with_open(
        "2014-01-01 *\n  Assets:Bank -10.00 USD\n  Assets:Cash 20.00 EUR @ USD\n",
    ));
    assert_eq!(
        last_postings(&l)[1].price.as_ref().unwrap().number,
        dec("0.5")
    );
    let l = clean(&with_open(
        "2014-01-01 *\n  Assets:Bank -10.00 USD\n  Assets:Cash EUR @ 0.5 USD\n",
    ));
    assert_eq!(last_postings(&l)[1].units.number, dec("20"));
}

#[test]
fn fills_the_cost_of_a_new_lot() {
    let l = clean(&with_open(
        "2014-01-01 *\n  Assets:Invest 10 HOOL {USD}\n  Assets:Cash -500.00 USD\n",
    ));
    assert_eq!(
        last_postings(&l)[0].cost.as_ref().unwrap().number,
        dec("50")
    );
}

#[test]
fn takes_the_currency_from_a_single_currency_account() {
    let src = "1990-01-01 open Assets:A USD\n1990-01-01 open Assets:B\n2014-01-01 *\n  Assets:A 40000.00\n  Assets:B -40000.00 USD\n";
    let l = clean(src);
    assert_eq!(units(last_postings(&l)[0]), "40000.00 USD");
    let src = "1990-01-01 open Assets:A\n1990-01-01 open Assets:B\n2014-01-01 *\n  Assets:A 40000.00\n  Assets:B -40000.00 USD\n";
    let l = clean(src);
    assert_eq!(
        units(last_postings(&l)[0]),
        "40000.00 USD",
        "the other postings agree on USD"
    );
    let src = "1990-01-01 open Assets:A\n1990-01-01 open Assets:B\n2014-01-01 *\n  Assets:A 2.00\n  Assets:B -1.00 USD\n  Assets:B -1.00 EUR\n";
    assert_eq!(codes(src), vec![Code::MissingCurrency]);
}

#[test]
fn reads_total_and_compound_costs() {
    let l = clean(&with_open(
        "2014-01-01 *\n  Assets:Invest 10 GOOG {{5021.20 USD}}\n  Assets:Invest 10 GOOG {502.12 # 9.95 USD}\n  Assets:Cash\n",
    ));
    let p = last_postings(&l);
    assert_eq!(p[0].cost.as_ref().unwrap().number, dec("502.12"));
    assert_eq!(p[1].cost.as_ref().unwrap().number, dec("503.115"));
    assert_eq!(p[2].units.number, dec("-10052.35"));
}

#[test]
fn dates_new_lots_by_the_transaction_unless_written() {
    let l = clean(&with_open(
        "2014-01-01 *\n  Assets:Invest 1 A {1.00 USD}\n  Assets:Invest 1 B {1.00 USD, 2010-05-05, \"x\"}\n  Assets:Cash\n",
    ));
    let p = last_postings(&l);
    assert_eq!(p[0].cost.as_ref().unwrap().date.to_string(), "2014-01-01");
    let b = p[1].cost.as_ref().unwrap();
    assert_eq!(
        (b.date.to_string(), b.label.as_deref()),
        ("2010-05-05".into(), Some("x"))
    );
}

const LOTS: &str = "\
2015-04-01 *
  Assets:Invest 25 HOOL {23.00 USD, \"first-lot\"}
  Assets:Cash
2015-05-01 *
  Assets:Invest 35 HOOL {27.00 USD}
  Assets:Cash
";

fn lots(sale: &str) -> String {
    with_open(&format!(
        "{LOTS}2015-05-15 *\n  Assets:Invest {sale}\n  Assets:Cash\n"
    ))
}

#[test]
fn reduces_the_one_lot_that_matches() {
    for spec in [
        "-12 HOOL {23.00 USD}",
        "-12 HOOL {2015-04-01}",
        "-12 HOOL {\"first-lot\"}",
    ] {
        let l = clean(&lots(spec));
        let cost = last_postings(&l)[0].cost.clone().unwrap();
        assert_eq!(cost.number, dec("23.00"), "{spec}");
    }
}

#[test]
fn reduces_all_matching_lots_when_the_total_matches() {
    let l = clean(&lots("-60 HOOL {}"));
    let p = last_postings(&l);
    assert_eq!(
        (units(p[0]), units(p[1])),
        ("-25 HOOL".into(), "-35 HOOL".into())
    );
    assert_eq!(units(p[2]), "1520.00 USD");
}

#[test]
fn an_ambiguous_reduction_is_an_error_under_strict() {
    assert_eq!(codes(&lots("-12 HOOL {}")), vec![Code::AmbiguousMatch]);
}

#[test]
fn fifo_takes_the_oldest_lots_first_and_lifo_the_youngest() {
    let fifo = lots("-28 HOOL {}").replace("open Assets:Invest\n", "open Assets:Invest \"FIFO\"\n");
    let l = clean(&fifo);
    let p = last_postings(&l);
    assert_eq!(
        (units(p[0]), units(p[1])),
        ("-25 HOOL".into(), "-3 HOOL".into())
    );
    let lifo = lots("-28 HOOL {}").replace("open Assets:Invest\n", "open Assets:Invest \"LIFO\"\n");
    let l = clean(&lifo);
    let p = last_postings(&l);
    assert_eq!(units(p[0]), "-28 HOOL");
    assert_eq!(p[0].cost.as_ref().unwrap().number, dec("27.00"));
}

#[test]
fn the_booking_method_option_sets_the_default() {
    let src = format!(
        "option \"booking_method\" \"FIFO\"\n{}",
        lots("-28 HOOL {}")
    );
    clean(&src);
}

#[test]
fn a_reduction_that_matches_no_lot_is_an_error() {
    assert_eq!(
        codes(&lots("-12 HOOL {99.00 USD}")),
        vec![Code::NoMatchingLot]
    );
}

#[test]
fn cannot_reduce_more_than_a_lot_holds() {
    assert_eq!(
        codes(&lots("-30 HOOL {23.00 USD}")),
        vec![Code::NotEnoughUnits]
    );
    let fifo = lots("-70 HOOL {}").replace("open Assets:Invest\n", "open Assets:Invest \"FIFO\"\n");
    assert_eq!(codes(&fifo), vec![Code::NotEnoughUnits]);
}

#[test]
fn holds_short_positions_at_cost_and_covers_them() {
    let src = with_open(
        "2014-05-23 *\n  Assets:Invest -10 MSFT {43.40 USD}\n  Assets:Cash 434.00 USD\n\
         2014-06-01 *\n  Assets:Invest 4 MSFT {43.40 USD}\n  Assets:Cash -173.60 USD\n",
    );
    let l = clean(&src);
    let covered = last_postings(&l)[0];
    assert_eq!(units(covered), "4 MSFT");
    assert_eq!(
        covered.cost.as_ref().unwrap().date.to_string(),
        "2014-05-23",
        "matched the short lot"
    );
}

#[test]
fn none_booking_appends_every_lot() {
    let src =
        with_open("2014-05-23 *\n  Assets:Invest -10 MSFT {43.40 USD}\n  Assets:Cash 434.00 USD\n")
            .replace("open Assets:Invest\n", "open Assets:Invest \"NONE\"\n");
    clean(&src);
}

#[test]
fn average_booking_merges_lots_at_their_average_cost() {
    let src =
        lots("-30 HOOL {}").replace("open Assets:Invest\n", "open Assets:Invest \"AVERAGE\"\n");
    let l = clean(&src);
    let cost = last_postings(&l)[0].cost.clone().unwrap();
    assert_eq!(cost.number.round_dp(4), dec("25.3333"));
    assert_eq!(cost.date.to_string(), "2015-04-01");
}

#[test]
fn rejects_negative_costs_and_prices() {
    assert_eq!(
        codes(&with_open(
            "2014-01-01 *\n  Assets:Invest 1 A {-1 USD}\n  Assets:Cash\n"
        )),
        vec![Code::NegativeCost]
    );
    assert_eq!(
        codes(&with_open(
            "2014-01-01 *\n  Assets:Bank 1 A @ -1 USD\n  Assets:Cash\n"
        )),
        vec![Code::NegativeCost]
    );
}

#[test]
fn reports_an_expression_without_a_value() {
    assert_eq!(
        codes(&with_open(
            "2014-01-01 *\n  Assets:Bank 1/0 USD\n  Assets:Cash\n"
        )),
        vec![Code::InvalidNumber]
    );
}

#[test]
fn applies_the_tag_stack() {
    let l = clean(&with_open(
        "pushtag #berlin\n2014-04-23 * \"Flight\" #own\n  Expenses:Food 1.00 USD\n  Assets:Cash\npoptag #berlin\n2014-04-24 *\n  Expenses:Food 1.00 USD\n  Assets:Cash\n",
    ));
    let tags: Vec<Vec<&str>> = txns(&l)
        .iter()
        .map(|t| t.tags.iter().map(|t| t.as_str()).collect())
        .collect();
    assert_eq!(tags, vec![vec!["own", "berlin"], vec![]]);
}

#[test]
fn warns_about_an_unbalanced_tag_stack() {
    assert_eq!(
        codes("pushtag #a\npoptag #b\n"),
        vec![Code::UnbalancedTagStack, Code::UnbalancedTagStack]
    );
}
