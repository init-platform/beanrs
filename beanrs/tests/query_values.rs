//! Operators, functions and ordering of the query language on every kind of value.
#![allow(clippy::cognitive_complexity)]

mod common;

use beanrs::query::{query, Output};

const JOURNAL: &str = r#"
2020-01-01 open Assets:Bank EUR
2020-01-01 open Assets:Shares
2020-01-01 open Expenses:Food
2020-01-01 open Income:Salary
2020-01-01 document Assets:Bank "a.pdf" #scan ^doc-1
2020-01-01 note Assets:Bank "opened"

2020-01-02 * "Employer" "Salary" #work
  Income:Salary  -100 EUR
  Assets:Bank     100 EUR

2020-01-03 * "Shop" "Food"
  Expenses:Food   10.5 EUR
  Assets:Bank

2020-01-04 * "Broker" "Shares"
  Assets:Shares   2 ABC {10 EUR}
  Assets:Shares   1 ABC {12 EUR, "late"}
  Assets:Bank   -32 EUR
"#;

fn run(q: &str) -> Result<Output, String> {
    query(&common::clean(JOURNAL), q).map_err(|e| e.to_string())
}

fn rows(q: &str) -> Vec<String> {
    match run(q) {
        Ok(Output::Table(t)) => t
            .rows
            .iter()
            .map(|r| {
                r.iter()
                    .map(|v| v.to_string())
                    .collect::<Vec<_>>()
                    .join(" | ")
            })
            .collect(),
        other => panic!("{q}: {other:?}"),
    }
}

fn count(q: &str) -> usize {
    match run(q) {
        Ok(Output::Entries(e)) => e.len(),
        other => panic!("{q}: {other:?}"),
    }
}

fn explain(q: &str) -> String {
    match run(&format!("EXPLAIN {q}")) {
        Ok(Output::Explain(t)) => t,
        other => panic!("{q}: {other:?}"),
    }
}

fn err(q: &str) -> String {
    run(q).expect_err(q)
}

#[test]
fn explain_renders_every_expression_form() {
    assert_eq!(
        explain("select distinct count(*), payee as p where not (payee = 'O\\'Neil' or narration in ('a', 'b')) \
                 and date >= 2020-01-02 and number < 1.5 and flag != NULL and TRUE != FALSE \
                 order by 1 desc, p limit 3;"),
        "SELECT DISTINCT count(*), payee AS p WHERE (((NOT ((payee = 'O\\'Neil') OR \
         (narration IN ('a', 'b'))) AND (date >= 2020-01-02)) AND (number < 1.5)) AND \
         (flag != NULL)) AND (TRUE != FALSE) ORDER BY 1 DESC, p LIMIT 3"
    );
    assert_eq!(
        explain("JOURNAL"),
        "SELECT date, flag, payee, narration, account, position, balance"
    );
    assert_eq!(
        explain("JOURNAL 'Bank' AT units FROM year = 2020"),
        "SELECT date, flag, payee, narration, account, units(position) AS position, \
         units(balance) AS balance FROM year = 2020 WHERE account ~ 'Bank'"
    );
}

#[test]
fn comparisons_of_numbers_strings_and_dates() {
    assert_eq!(rows("SELECT count(*) WHERE year = 2020.0"), vec!["7"]);
    assert_eq!(
        rows("SELECT count(*) WHERE number <= 2 AND number >= 1"),
        vec!["2"]
    );
    assert_eq!(rows("SELECT count(*) WHERE payee != 'Shop'"), vec!["5"]);
    assert_eq!(rows("SELECT count(*) WHERE '2020-01-03' = date"), vec!["2"]);
    assert_eq!(rows("SELECT count(*) WHERE cost_label = NULL"), vec!["6"]);
    assert!(rows("SELECT count(*) WHERE cost_number > NULL").is_empty());
    assert!(err("SELECT count(*) WHERE payee > 1").contains("cannot compare string with integer"));
}

#[test]
fn search_and_membership() {
    assert_eq!(rows("SELECT count(*) WHERE account ~ narration"), vec!["4"]);
    assert!(rows("SELECT count(*) WHERE account ~ cost_label").is_empty());
    assert_eq!(rows("SELECT count(*) WHERE cost_label ~ 'l'"), vec!["1"]);
    assert_eq!(
        rows("SELECT count(*) WHERE 'work' IN tags OR 'x' IN NULL OR NULL IN tags"),
        vec!["2"]
    );
    assert!(
        err("SELECT count(*) WHERE account ~ number").contains("pattern of `~` must be a string")
    );
    assert!(err("SELECT count(*) WHERE account ~ '('").contains("invalid regular expression"));
    assert!(err("SELECT count(*) WHERE account ~ payee || 1").contains("unexpected character"));
    assert!(err("SELECT count(*) WHERE number ~ 'x'").contains("`~` needs a string"));
    assert!(err("SELECT count(*) WHERE 'x' IN payee").contains("must be a set or a list"));
}

#[test]
fn ordering_works_on_every_type() {
    assert_eq!(
        rows("SELECT price, cost_label WHERE account ~ 'Shares' ORDER BY cost_label DESC"),
        vec![" | late", " | "]
    );
    assert_eq!(
        rows("SELECT tags WHERE number > 0 ORDER BY tags DESC LIMIT 1"),
        vec!["work"]
    );
    assert_eq!(
        rows("SELECT position WHERE currency = 'ABC' ORDER BY position DESC"),
        vec![
            "1 ABC {12 EUR, 2020-01-04, \"late\"}",
            "2 ABC {10 EUR, 2020-01-04}"
        ]
    );
    assert_eq!(
        rows("SELECT balance WHERE currency = 'ABC' ORDER BY balance DESC LIMIT 1"),
        vec!["2 ABC {10 EUR, 2020-01-04}, 1 ABC {12 EUR, 2020-01-04, \"late\"}"]
    );
    assert_eq!(
        rows("SELECT weight WHERE number > 0 ORDER BY weight LIMIT 1"),
        vec!["10.5 EUR"]
    );
    assert_eq!(
        rows("SELECT number > 5 AS big WHERE account ~ 'Food' ORDER BY big"),
        vec!["TRUE"]
    );
    assert_eq!(
        rows("SELECT date ORDER BY date DESC LIMIT 1"),
        vec!["2020-01-04"]
    );
}

#[test]
fn aggregates_on_strings_and_numbers() {
    assert_eq!(
        rows("SELECT min(payee), max(payee), sum(year), min(cost_label), max(cost_label)"),
        vec!["Broker | Shop | 14140 | late | late"]
    );
    assert_eq!(
        rows("SELECT sum(number), sum(position) WHERE account ~ 'Shares' GROUP BY cost_label ORDER BY 1"),
        vec!["1 | 1 ABC {12 EUR, 2020-01-04, \"late\"}", "2 | 2 ABC {10 EUR, 2020-01-04}"]
    );
    assert!(rows("SELECT sum(number) WHERE FALSE").is_empty());
}

#[test]
fn sum_rejects_what_it_cannot_add() {
    assert!(err("SELECT sum(date)").contains("SUM cannot take a date"));
}

#[test]
fn functions_on_null_and_wrong_types() {
    assert_eq!(
        rows("SELECT length(payee), length(NULL), length(balance), year(NULL), str(NULL), currency(NULL), \
              parent('Assets'), parent(NULL), units(NULL), number(position) \
              WHERE account ~ 'Food'"),
        vec!["4 |  | 1 |  |  |  |  |  |  | 10.5"]
    );
    assert!(err("SELECT length(number)").contains("LENGTH cannot take a number"));
    assert!(err("SELECT year(payee)").contains("cannot take a string"));
    assert!(err("SELECT parent(number)").contains("cannot take a number"));
    assert!(err("SELECT root(account, 0)").contains("ROOT as a count"));
    assert!(err("SELECT number(payee)").contains("NUMBER or CURRENCY"));
    assert!(err("SELECT meta(1)").contains("as a key"));
    assert!(err("SELECT has_account(1)").contains("HAS_ACCOUNT cannot take"));
    assert!(err("SELECT count(*) FROM has_account('(')").contains("invalid regular expression"));
    assert!(err("SELECT count(payee, date)").contains("COUNT takes one argument"));
    assert!(
        err("SELECT *, date").contains("unexpected text")
            || err("SELECT *, date").contains("found")
    );
    assert!(err("SELECT count(*) WHERE date = *").contains("expected an expression"));
    assert!(err("SELECT count(*) GROUP BY 1").contains("cannot group by an aggregate"));
}

#[test]
fn entry_columns_on_other_directives() {
    assert_eq!(count("PRINT FROM type = 'open' AND account ~ 'Bank'"), 1);
    assert_eq!(count("PRINT FROM 'scan' IN tags AND 'doc-1' IN links"), 1);
    assert_eq!(
        count("PRINT FROM has_account('Bank') AND type != 'transaction'"),
        3
    );
    assert_eq!(
        count("PRINT FROM filename = 'main.beancount' AND flag = NULL"),
        6
    );
    assert_eq!(
        count("PRINT FROM payee = NULL AND narration = NULL AND description = NULL"),
        6
    );
    assert_eq!(count("PRINT FROM description = 'Shop | Food'"), 1);
    assert_eq!(count("PRINT FROM CLOSE ON 2020-01-03"), 7);
}

#[test]
fn clear_without_close_uses_the_last_date() {
    assert_eq!(
        rows("SELECT date, account, position FROM CLEAR WHERE flag = 'T' ORDER BY account"),
        vec![
            "2020-01-04 | Equity:Earnings:Current | 10.5 EUR",
            "2020-01-04 | Equity:Earnings:Current | -100 EUR",
            "2020-01-04 | Expenses:Food | -10.5 EUR",
            "2020-01-04 | Income:Salary | 100 EUR",
        ]
    );
}

#[test]
fn parser_edge_cases() {
    assert_eq!(rows("select count(*) where number = -32"), vec!["1"]);
    assert_eq!(rows("SELECT date FROM year = 2020 LIMIT 0").len(), 0);
    assert!(err("SELECT date LIMIT -1").contains("expected a number after LIMIT"));
    assert!(err("SELECT date AS 1").contains("expected a name after AS"));
    assert!(err("BALANCES AT 1").contains("expected a function name after AT"));
    assert!(err("SELECT date FROM OPEN 2020-01-01").contains("expected ON"));
    assert!(err("SELECT date FROM OPEN ON 'x'").contains("expected a date"));
    assert!(err("SELECT date ORDER date").contains("expected BY"));
    assert!(err("SELECT (date, payee").contains("expected `)`"));
    assert!(err("SELECT 99999999999999999999").contains("invalid number"));
    assert!(err("SELECT date WHERE payee = \"x").contains("unterminated string"));
    assert!(err("SELECT date WHERE payee = 'x\\").contains("unterminated string"));
    assert_eq!(rows("SELECT \"a\\\"b\""), vec!["a\"b"; 7]);
}
