//! Printing processed directives as Beancount text.

mod common;

use beanrs::core::print;
use beanrs::syntax::parse;

const EVERYTHING: &str = include_str!("journals/everything.beancount");

#[test]
fn printed_journal_parses_without_problems() {
    let ledger = common::ledger(EVERYTHING);
    let text = print(&ledger.directives);
    let again = parse(&text);
    assert_eq!(again.diagnostics, vec![], "{text}");
    assert_eq!(again.dated().count(), ledger.directives.len());
}

#[test]
fn every_directive_prints_in_canonical_form() {
    let text = print(&common::ledger(EVERYTHING).directives);
    for line in [
        "2020-01-01 open Assets:Bank:Current EUR,JPY \"FIFO\"",
        "  institution: \"Test Bank\"",
        "2020-01-01 commodity EUR",
        "2020-01-02 pad Assets:Bank:Current Equity:Opening-Balances",
        "2020-01-03 balance Assets:Cash 15.5 ~ 0.01 EUR",
        "2020-01-05 * \"Employer\" \"Salary for December\" #work #january ^payslip-12",
        "    receipt: TRUE",
        "  Assets:Bank:Current  -100.00 EUR @ 117.20 JPY",
        "  Assets:Broker:Shares  10 HOOL {50.00 EUR, 2020-01-08, \"lot-1\"}",
        "2020-01-10 price HOOL 52.00 EUR",
        "2020-01-10 document Assets:Bank:Current \"statements/2020-01.pdf\"",
        "2020-01-10 event \"location\" \"Lisbon\"",
        "2020-01-10 custom \"budget\" Expenses:Food \"monthly\" 300.00 EUR TRUE 2020-02-01 7",
        "2020-12-31 close Assets:Cash",
    ] {
        assert!(
            text.lines().any(|l| l.starts_with(line)),
            "missing `{line}` in\n{text}"
        );
    }
    assert!(
        text.contains("query \"cash\" \"SELECT account, sum(position) WHERE account ~ 'Cash'\"")
    );
    assert!(text.contains("note Assets:Bank:Current \"Called the bank\nabout the card\""));
}

#[test]
fn metadata_of_every_kind_prints_back() {
    let src = "2020-01-01 open Assets:Cash\n  a: \"text\"\n  b: Assets:Cash\n  c: EUR\n  d: 2020-01-02\n  e: #tag\n  f: ^link\n  g: FALSE\n  h: 1.5\n  i: 2 EUR\n  j:\n";
    let text = print(&common::ledger(src).directives);
    assert_eq!(text, src);
}

#[test]
fn transactions_without_payee_or_narration() {
    let src = "2020-01-01 open Assets:Cash\n2020-01-01 open Expenses:Food\n\n\
               2020-01-02 *\n  Expenses:Food  1 EUR\n  ! Assets:Cash  -1 EUR\n\n\
               2020-01-03 * \"Shop\" \"\"\n  Expenses:Food  1 EUR\n  Assets:Cash  -1 EUR\n";
    let text = print(&common::ledger(src).directives);
    assert!(text.contains("2020-01-02 *\n"));
    assert!(text.contains("  ! Assets:Cash  -1 EUR\n"));
    assert!(text.contains("2020-01-03 * \"Shop\" \"\"\n"));
}
