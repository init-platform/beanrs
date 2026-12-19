//! The query language over a small hand-written journal.
#![allow(clippy::cognitive_complexity)]

mod common;

use beanrs::core::{self, Ledger, SourceFile};
use beanrs::query::{query, to_csv, to_text, Output, Table, Value};
use beanrs::syntax::parse;

const JOURNAL: &str = r#"
2014-01-01 open Assets:Bank USD
2014-01-01 open Assets:Invest:VEA
2014-01-01 open Assets:Invest:Cash CAD
2014-01-01 open Income:Salary
2014-01-01 open Expenses:Food:Restaurant
2014-01-01 open Expenses:Food:Groceries

2014-01-05 * "Employer" "Salary" #work
  Assets:Bank     1000.00 USD
  Income:Salary  -1000.00 USD

2014-02-10 * "Uncle Boons" "Dinner" #trip-new-york ^bill-1
  trip: "ny"
  Expenses:Food:Restaurant  50.00 USD
  Assets:Bank

2014-02-11 * "Corner" "Groceries" #trip-new-york
  Expenses:Food:Groceries  30.00 USD
  Assets:Bank

2015-01-05 * "Employer" "Salary"
  Assets:Bank     1000.00 USD
  Income:Salary  -1000.00 USD

2015-03-01 * "Restaurant" "Lunch"
  Expenses:Food:Restaurant  20.00 USD
    note: "posting meta"
  Assets:Bank

2015-04-01 * "Exchange" "Buy CAD"
  Assets:Invest:Cash  135.00 CAD @ 0.80 USD
  Assets:Bank        -108.00 USD

2015-04-02 * "Broker" "Buy VEA"
  Assets:Invest:VEA    50 VEA {1.35 CAD}
  Assets:Invest:Cash  -67.50 CAD

2015-06-01 price VEA 1.45 CAD
"#;

fn ledger() -> Ledger {
    common::clean(JOURNAL)
}

fn table(q: &str) -> Table {
    match query(&ledger(), q) {
        Ok(Output::Table(t)) => t,
        other => panic!("expected a table for {q}: {other:?}"),
    }
}

/// Rows as text, cells joined by ` | `.
fn rows(q: &str) -> Vec<String> {
    table(q)
        .rows
        .iter()
        .map(|r| {
            r.iter()
                .map(|v| v.to_string())
                .collect::<Vec<_>>()
                .join(" | ")
        })
        .collect()
}

fn error(q: &str) -> String {
    match query(&ledger(), q) {
        Err(e) => e.to_string(),
        Ok(o) => panic!("expected an error for {q}, got {o:?}"),
    }
}

fn entries(q: &str) -> Vec<beanrs::core::Directive> {
    match query(&ledger(), q) {
        Ok(Output::Entries(e)) => e,
        other => panic!("expected entries for {q}: {other:?}"),
    }
}

#[test]
fn select_filters_postings_with_regex_sets_and_not() {
    let q = "SELECT date, payee WHERE account ~ 'Expenses:Food' \
             AND 'trip-new-york' IN tags AND NOT payee = 'Corner';";
    assert_eq!(rows(q), vec!["2014-02-10 | Uncle Boons"]);
}

#[test]
fn column_names_are_aliases_or_the_expression_text() {
    let t = table("select date as d, cost(sum(position)), YEAR(date) group by 1, 3");
    assert_eq!(t.columns, vec!["d", "cost(sum(position))", "year(date)"]);
}

#[test]
fn balance_is_the_running_sum_of_the_selected_postings() {
    assert_eq!(
        rows("SELECT date, position, balance WHERE account ~ 'Restaurant'"),
        vec![
            "2014-02-10 | 50.00 USD | 50.00 USD",
            "2015-03-01 | 20.00 USD | 70.00 USD"
        ]
    );
}

#[test]
fn group_by_sums_positions_into_inventories() {
    assert_eq!(
        rows("SELECT account, sum(position) WHERE account ~ 'Expenses' GROUP BY account ORDER BY account"),
        vec!["Expenses:Food:Groceries | 30.00 USD", "Expenses:Food:Restaurant | 70.00 USD"]
    );
}

#[test]
fn group_by_accepts_positions_and_aliases_and_can_be_left_out() {
    let expected = vec!["Income:Salary | -2000.00 USD"];
    assert_eq!(
        rows("SELECT account AS a, sum(position) WHERE account ~ 'Income' GROUP BY a"),
        expected
    );
    assert_eq!(
        rows("SELECT account, sum(position) WHERE account ~ 'Income' GROUP BY 1"),
        expected
    );
    assert_eq!(
        rows("SELECT account, sum(position) WHERE account ~ 'Income'"),
        expected
    );
}

#[test]
fn aggregates_count_first_last_min_max_sum() {
    assert_eq!(
        rows(
            "SELECT count(*), first(date), last(date), min(number), max(number), sum(number) \
              WHERE account ~ 'Restaurant'"
        ),
        vec!["2 | 2014-02-10 | 2015-03-01 | 20.00 | 50.00 | 70.00"]
    );
}

#[test]
fn an_aggregate_over_no_rows_gives_one_row() {
    assert_eq!(
        rows("SELECT count(*), sum(number) WHERE account ~ 'Nothing'"),
        vec!["0 | "]
    );
}

#[test]
fn distinct_order_desc_and_limit() {
    assert_eq!(
        rows("SELECT DISTINCT payee WHERE account ~ 'Income'"),
        vec!["Employer"]
    );
    assert_eq!(
        rows("SELECT date, number WHERE account ~ 'Bank' ORDER BY number DESC, date LIMIT 2"),
        vec!["2014-01-05 | 1000.00", "2015-01-05 | 1000.00"]
    );
}

#[test]
fn order_by_an_expression_that_is_not_a_target() {
    assert_eq!(
        rows("SELECT payee WHERE account ~ 'Restaurant' ORDER BY date DESC"),
        vec!["Restaurant", "Uncle Boons"]
    );
}

#[test]
fn from_filters_whole_transactions() {
    assert_eq!(rows("SELECT count(*) FROM year = 2014"), vec!["6"]);
    assert_eq!(
        rows("SELECT count(*) FROM has_account('Groceries')"),
        vec!["2"]
    );
    assert_eq!(rows("SELECT count(*) FROM 'work' IN tags"), vec!["2"]);
    assert_eq!(rows("SELECT count(*) FROM account ~ 'Invest'"), vec!["4"]);
}

#[test]
fn the_four_amounts_of_a_position() {
    assert_eq!(
        rows(
            "SELECT units(position), cost(position), weight(position), value(position) \
              WHERE currency = 'VEA'"
        ),
        vec!["50 VEA | 67.50 CAD | 67.50 CAD | 72.50 CAD"]
    );
    assert_eq!(
        rows(
            "SELECT position, units(position), cost(position), weight(position), value(position) \
              WHERE currency = 'CAD' AND number > 0"
        ),
        vec!["135.00 CAD @ 0.80 USD | 135.00 CAD | 135.00 CAD | 108.0000 USD | 135.00 CAD"]
    );
}

#[test]
fn positions_at_cost_show_their_lot() {
    assert_eq!(
        rows("SELECT position, cost_number, cost_currency, cost_date WHERE currency = 'VEA'"),
        vec!["50 VEA {1.35 CAD, 2015-04-02} | 1.35 | CAD | 2015-04-02"]
    );
}

#[test]
fn inventory_functions_keep_each_currency() {
    assert_eq!(
        rows("SELECT units(sum(position)), cost(sum(position)) WHERE account ~ 'Invest'"),
        vec!["67.50 CAD, 50 VEA | 135.00 CAD"]
    );
}

#[test]
fn simple_functions() {
    assert_eq!(
        rows(
            "SELECT parent(account), leaf(account), root(account, 2), length(tags), str(year), \
              number(weight), currency(weight) WHERE date = 2014-02-11 AND account ~ 'Groceries'"
        ),
        vec!["Expenses:Food | Groceries | Expenses:Food | 1 | 2014 | 30.00 | USD"]
    );
    assert_eq!(
        rows(
            "SELECT description, other_accounts, links, type, month, day \
              WHERE date = 2014-02-10 AND account ~ 'Restaurant'"
        ),
        vec!["Uncle Boons | Dinner | Assets:Bank | bill-1 | transaction | 2 | 10"]
    );
}

#[test]
fn metadata_of_postings_and_entries() {
    assert_eq!(
        rows("SELECT entry_meta('trip'), meta('trip'), any_meta('trip') WHERE account ~ 'Restaurant' AND year = 2014"),
        vec!["ny |  | ny"]
    );
    assert_eq!(
        rows("SELECT meta('note') WHERE meta('note') != NULL"),
        vec!["posting meta"]
    );
}

#[test]
fn null_equals_null_and_strings_compare_with_dates() {
    assert_eq!(rows("SELECT count(*) WHERE NULL = NULL"), vec!["14"]);
    assert_eq!(
        rows("SELECT count(*) WHERE date >= '2015-04-01'"),
        vec!["4"]
    );
    assert_eq!(
        rows("SELECT count(*) WHERE cost_date < 2016-01-01"),
        vec!["1"]
    );
}

#[test]
fn in_accepts_a_list() {
    assert_eq!(
        rows("SELECT DISTINCT payee WHERE payee IN ('Corner', 'Broker') ORDER BY payee"),
        vec!["Broker", "Corner"]
    );
}

#[test]
fn journal_is_a_select_with_a_running_balance() {
    let t = table("JOURNAL 'Restaurant'");
    assert_eq!(
        t.columns,
        vec![
            "date",
            "flag",
            "payee",
            "narration",
            "account",
            "position",
            "balance"
        ]
    );
    assert_eq!(t.rows.len(), 2);
    assert_eq!(t.rows[1][6].to_string(), "70.00 USD");
    let at_cost = table("JOURNAL 'VEA' AT cost");
    assert_eq!(at_cost.rows[0][5].to_string(), "67.50 CAD");
}

#[test]
fn balances_lists_every_account_in_order() {
    assert_eq!(
        rows("BALANCES"),
        vec![
            "Assets:Bank | 1792.00 USD",
            "Assets:Invest:Cash | 67.50 CAD",
            "Assets:Invest:VEA | 50 VEA {1.35 CAD, 2015-04-02}",
            "Expenses:Food:Groceries | 30.00 USD",
            "Expenses:Food:Restaurant | 70.00 USD",
            "Income:Salary | -2000.00 USD",
        ]
    );
    assert_eq!(
        rows("BALANCES AT units FROM has_account('VEA')")[1],
        "Assets:Invest:VEA | 50 VEA"
    );
}

#[test]
fn print_selects_entries_that_parse_back() {
    let e = entries("PRINT FROM has_account('Groceries')");
    assert_eq!(e.len(), 2);
    let text = core::print(&e);
    let again = core::process(&[SourceFile {
        name: "p".into(),
        syntax: parse(&text),
    }]);
    let errors: Vec<_> = again
        .diagnostics
        .iter()
        .filter(|d| d.severity() == core::Severity::Error && d.code != core::Code::UnknownAccount)
        .collect();
    assert!(errors.is_empty(), "{errors:?}\n{text}");
    assert!(text.contains("2014-02-11 * \"Corner\" \"Groceries\" #trip-new-york"));
    assert_eq!(entries("PRINT FROM type = 'price'").len(), 1);
    assert_eq!(entries("PRINT").len(), ledger().directives.len());
}

#[test]
fn ids_are_stable_and_select_one_entry() {
    let first = rows("SELECT DISTINCT id WHERE account ~ 'Groceries'");
    assert_eq!(
        first,
        rows("SELECT DISTINCT id WHERE account ~ 'Groceries'")
    );
    assert_eq!(first[0].len(), 32);
    let e = entries(&format!("PRINT FROM id = '{}'", first[0]));
    assert_eq!(e.len(), 1);
    assert_eq!(e[0].date.to_string(), "2014-02-11");
}

#[test]
fn explain_shows_the_statement_that_runs() {
    let text = |q: &str| match query(&ledger(), q) {
        Ok(Output::Explain(t)) => t,
        other => panic!("{other:?}"),
    };
    assert_eq!(
        text("EXPLAIN SELECT * FROM year = 2014"),
        "SELECT date, flag, payee, narration, account, position FROM year = 2014"
    );
    assert_eq!(
        text("explain balances at cost from open on 2015-01-01 close clear"),
        "SELECT account, cost(sum(position)) AS balance FROM OPEN ON 2015-01-01 CLOSE CLEAR \
         GROUP BY account ORDER BY account"
    );
    assert_eq!(
        text("EXPLAIN PRINT FROM flag = 'S'"),
        "PRINT FROM flag = 'S'"
    );
    assert!(text("EXPLAIN JOURNAL 'Bank'").ends_with("WHERE account ~ 'Bank'"));
}

#[test]
fn open_summarizes_the_past_into_opening_balances() {
    assert_eq!(
        rows("SELECT account, sum(position) FROM OPEN ON 2015-01-01 GROUP BY 1 ORDER BY 1"),
        vec![
            "Assets:Bank | 1792.00 USD",
            "Assets:Invest:Cash | 67.50 CAD",
            "Assets:Invest:VEA | 50 VEA {1.35 CAD, 2015-04-02}",
            "Equity:Earnings:Previous | -920.00 USD",
            "Equity:Opening-Balances | ",
            "Expenses:Food:Restaurant | 20.00 USD",
            "Income:Salary | -1000.00 USD",
        ]
    );
    let summary = entries("PRINT FROM flag = 'S' AND account ~ 'Bank' OPEN ON 2015-01-01");
    assert_eq!(summary.len(), 1);
    assert_eq!(summary[0].date.to_string(), "2014-12-31");
    assert!(core::print(&summary).contains("Opening balance for 'Assets:Bank' (Summarization)"));
}

#[test]
fn an_income_statement_and_a_balance_sheet_for_a_year() {
    let period = "FROM OPEN ON 2015-01-01 CLOSE ON 2016-01-01";
    assert_eq!(
        rows(&format!("SELECT account, sum(position) {period} WHERE account ~ 'Income|Expenses' GROUP BY 1 ORDER BY 1")),
        vec!["Expenses:Food:Restaurant | 20.00 USD", "Income:Salary | -1000.00 USD"]
    );
    assert_eq!(
        rows(&format!("SELECT account, sum(position) {period} CLEAR WHERE account ~ 'Earnings' GROUP BY 1 ORDER BY 1")),
        vec!["Equity:Earnings:Current | -980.00 USD", "Equity:Earnings:Previous | -920.00 USD"]
    );
    let cleared = table(&format!(
        "SELECT sum(position) {period} CLEAR WHERE account ~ 'Income|Expenses'"
    ));
    assert_eq!(cleared.rows[0][0], Value::Inventory(Default::default()));
}

#[test]
fn close_records_conversions_at_a_zero_price() {
    assert_eq!(
        rows("SELECT sum(position) FROM CLOSE ON 2016-01-01 WHERE account ~ 'Conversions'"),
        vec!["-135.00 CAD, 108.00 USD"]
    );
    assert_eq!(
        rows("SELECT price FROM CLOSE WHERE account ~ 'Conversions:Current' LIMIT 1"),
        vec!["0 NOTHING"]
    );
    assert_eq!(rows("SELECT count(*) FROM CLOSE ON 2014-02-11"), vec!["4"]);
}

#[test]
fn errors_name_the_problem() {
    assert!(error("SELECT nothing").contains("unknown column `nothing`"));
    assert!(error("SELECT foo(date)").contains("unknown function `foo`"));
    assert!(error("SELECT date WHERE sum(number) > 0").contains("not allowed here"));
    assert!(error("SELECT date FROM position = 1").contains("not available in FROM"));
    assert!(error("SELECT account, date, sum(number) GROUP BY account")
        .contains("`date` must be in GROUP BY"));
    assert!(error("SELECT date GROUP BY date").contains("needs an aggregate"));
    assert!(error("SELECT sum(sum(number))").contains("inside another aggregate"));
    assert!(error("SELECT date WHERE account ~ '('").contains("invalid regular expression"));
    assert!(error("SELECT date WHERE date < 5").contains("cannot compare date with integer"));
    assert!(error("SELECT units(date)").contains("UNITS cannot take a date"));
    assert!(error("SELECT root(account)").contains("ROOT takes 2 argument(s)"));
    assert!(error("SELECT date ORDER BY 9").contains("does not name a target"));
    assert_eq!(
        error("SELECT date WHERE"),
        "expected an expression, found end of query (at character 18)"
    );
    assert!(error("SELECT 'open").contains("unterminated string"));
    assert!(error("DELETE").contains("expected SELECT"));
    assert!(error("SELECT date LIMIT 1 2").contains("unexpected text"));
    assert!(error("SELECT date WHERE date = 2014-13-01").contains("invalid date"));
    assert!(error("SELECT date WHERE 1 AND payee = 'a'").contains("expected a boolean"));
}

#[test]
fn tables_render_as_text_and_csv() {
    let t = table("SELECT account, sum(position) WHERE account ~ 'Invest' GROUP BY 1 ORDER BY 1");
    assert_eq!(
        to_text(&t),
        "account                             sum(position)\n\
         ------------------  -----------------------------\n\
         Assets:Invest:Cash                      67.50 CAD\n\
         Assets:Invest:VEA   50 VEA {1.35 CAD, 2015-04-02}\n"
    );
    let multi = table("SELECT sum(position) WHERE account ~ 'Invest'");
    assert_eq!(to_text(&multi).lines().count(), 4);
    assert_eq!(
        to_csv(&table(
            "SELECT payee, units(sum(position)) WHERE account ~ 'Invest' GROUP BY 1 ORDER BY 1"
        )),
        "payee,units(sum(position))\nBroker,\"-67.50 CAD, 50 VEA\"\nExchange,135.00 CAD\n"
    );
}
