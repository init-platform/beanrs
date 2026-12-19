//! The `beanrs` command over journals kept in memory.

use beanrs::MemorySource;
use beanrs_cli::{run, Outcome, USAGE};

const MAIN: &str = "\
option \"title\" \"Test\"
include \"food.beancount\"
2020-01-01 open Assets:Cash
2020-01-01 open Expenses:Food

2020-01-02 * \"Shop\" \"Bread\"
  Expenses:Food   2.50 EUR
  Assets:Cash
";

const FOOD: &str = "\
2020-01-03 * \"Market\" \"Apples\"
  Expenses:Food   1.00 EUR
  Assets:Cash
";

const BROKEN: &str = "\
2020-01-01 open Assets:Cash
2020-01-01 open Expenses:Food

2020-01-03 * \"Market\" \"Apples\"
  Expenses:Food   1.00 EUR
  Assets:Cash    -2.00 EUR
";

fn source() -> MemorySource {
    MemorySource::new()
        .with("main.beancount", MAIN)
        .with("food.beancount", FOOD)
        .with("broken.beancount", BROKEN)
        .with("messy.beancount", "2020-01-01   open   Assets:Cash\n")
}

fn cmd(args: &[&str]) -> Outcome {
    let args: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
    run(&args, &source())
}

#[test]
fn version_and_help() {
    assert_eq!(
        cmd(&["--version"]).stdout,
        format!("beanrs {}\n", beanrs::VERSION)
    );
    assert_eq!(cmd(&[]).stdout, USAGE);
    assert_eq!(cmd(&["--help"]).code, 0);
}

#[test]
fn unknown_commands_show_usage() {
    let o = cmd(&["frobnicate", "x"]);
    assert_eq!(o.code, 2);
    assert!(o
        .stderr
        .starts_with("beanrs: cannot understand `frobnicate`"));
    assert!(o.stderr.ends_with(USAGE));
}

#[test]
fn check_reports_problems_with_file_line_and_column() {
    let o = cmd(&["check", "broken.beancount"]);
    assert_eq!(o.code, 1);
    assert_eq!(
        o.stdout,
        "broken.beancount:4:1: error[core/unbalanced]: transaction does not balance: -1.00 EUR\n\
         3 directives, 1 errors, 0 warnings\n"
    );
    let missing = cmd(&["check", "none.beancount"]);
    assert_eq!(missing.code, 1);
    assert!(missing.stdout.starts_with("none.beancount: error[loader/"));
}

#[test]
fn check_passes_a_clean_journal() {
    let o = cmd(&["check", "messy.beancount"]);
    assert_eq!(
        (o.code, o.stdout.as_str()),
        (0, "1 directives, 0 errors, 0 warnings\n")
    );
}

#[test]
fn format_prints_canonical_text() {
    assert_eq!(
        cmd(&["format", "messy.beancount"]).stdout,
        "2020-01-01 open Assets:Cash\n"
    );
    let missing = cmd(&["format", "none.beancount"]);
    assert_eq!(missing.code, 2);
    assert!(missing
        .stderr
        .starts_with("beanrs: cannot read none.beancount"));
}

#[test]
fn query_prints_tables_csv_entries_and_explanations() {
    let q = "SELECT payee, position WHERE account ~ 'Food' ORDER BY payee";
    let text = cmd(&["query", "main.beancount", q]);
    assert_eq!(
        text.stdout,
        "payee   position\n------  --------\nMarket  1.00 EUR\nShop    2.50 EUR\n"
    );
    assert_eq!(text.stderr, "");
    let broken = cmd(&["query", "broken.beancount", "SELECT count(*)"]);
    assert!(broken.stderr.contains("the journal has 1 errors"));
    assert_eq!(
        cmd(&["query", "main.beancount", q, "--csv"]).stdout,
        "payee,position\nMarket,1.00 EUR\nShop,2.50 EUR\n"
    );
    assert_eq!(cmd(&["query", "main.beancount", "--csv", q]).code, 0);
    let print = cmd(&["query", "messy.beancount", "PRINT"]);
    assert_eq!(
        (print.stdout.as_str(), print.stderr.as_str()),
        ("2020-01-01 open Assets:Cash\n", "")
    );
    assert_eq!(
        cmd(&["query", "messy.beancount", "EXPLAIN PRINT"]).stdout,
        "PRINT\n"
    );
    let bad = cmd(&["query", "messy.beancount", "SELECT nothing"]);
    assert_eq!(
        (bad.code, bad.stderr.as_str()),
        (2, "beanrs: unknown column `nothing`\n")
    );
}
