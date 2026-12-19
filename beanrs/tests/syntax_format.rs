//! Printing back: canonical layout, nothing lost, stable output.

// Complexity limits are for library code; tests list many cases in a row.
#![allow(clippy::cognitive_complexity)]

use beanrs::syntax::{format, parse, Dated, DatedKind, MetaEntry, Span, SyntaxFile};

const EVERYTHING: &str = include_str!("journals/everything.beancount");

fn reformat(src: &str) -> String {
    format(&parse(src))
}

#[test]
fn the_sample_journal_parses_without_problems() {
    let file = parse(EVERYTHING);
    assert_eq!(file.diagnostics, vec![]);
    assert_eq!(file.dated().count(), 23);
}

#[test]
fn formatting_twice_gives_the_same_text() {
    let once = reformat(EVERYTHING);
    assert_eq!(reformat(&once), once);
}

/// Directives without positions, to compare two parses of different text.
fn meaning(file: &SyntaxFile) -> Vec<Dated> {
    let no_spans =
        |meta: &mut Vec<MetaEntry>| meta.iter_mut().for_each(|m| m.span = Span::default());
    file.dated()
        .cloned()
        .map(|mut d| {
            no_spans(&mut d.meta);
            if let DatedKind::Transaction(t) = &mut d.kind {
                for p in &mut t.postings {
                    p.span = Span::default();
                    no_spans(&mut p.meta);
                }
            }
            d
        })
        .collect()
}

#[test]
fn formatting_keeps_the_meaning() {
    let before = parse(EVERYTHING);
    let after = parse(&format(&before));
    assert_eq!(after.diagnostics, vec![]);
    assert_eq!(after.items.len(), before.items.len());
    assert_eq!(meaning(&after), meaning(&before));
    assert_eq!(
        after.undated().collect::<Vec<_>>(),
        before.undated().collect::<Vec<_>>()
    );
}

#[test]
fn keeps_comments_blank_lines_and_ignored_lines() {
    let out = reformat(EVERYTHING);
    for kept in [
        ";; A hand-written journal that uses every directive of the format.",
        "* Accounts",
        "  ; paid by card",
        "; net pay",
        "  ; done",
    ] {
        assert!(out.contains(kept), "lost {kept:?} in\n{out}");
    }
    assert_eq!(
        out.matches("\n\n").count(),
        EVERYTHING.matches("\n\n").count()
    );
}

#[test]
fn aligns_the_currencies_of_all_postings() {
    let out = reformat("2020-01-01 *\n  Assets:A 1.00 EUR\n  Expenses:Long:Name:Here -1.00 EUR\n\n2020-01-02 *\n  Assets:B -100 EUR\n  Assets:C\n");
    let columns: Vec<usize> = out
        .lines()
        .filter(|l| l.ends_with("EUR"))
        .map(|l| l.chars().count() - 3)
        .collect();
    assert_eq!(columns.len(), 3);
    assert!(columns.iter().all(|c| *c == columns[0]), "{out}");
    assert!(out.contains("\n  Assets:C\n"));
}

#[test]
fn prints_directives_in_canonical_form() {
    let src = "2020/01/01   open   Assets:Bank   EUR ,JPY\n2020-01-02 balance Assets:Bank  1.0~0.1   EUR\noption   \"a\"   \"b\"   ; why\n2020-01-03 *  \"x\"\n  Assets:Bank   1   EUR{  2 USD ,  2020-01-01 }@ 3 USD\n    note:   \"n\"\n  Assets:Other\n";
    let out = reformat(src);
    assert!(
        out.starts_with("2020-01-01 open Assets:Bank EUR,JPY\n"),
        "{out}"
    );
    assert!(
        out.contains("2020-01-02 balance Assets:Bank 1.0 ~ 0.1 EUR\n"),
        "{out}"
    );
    assert!(out.contains("option \"a\" \"b\"  ; why\n"), "{out}");
    assert!(
        out.contains(" 1 EUR {2 USD, 2020-01-01} @ 3 USD\n    note: \"n\"\n"),
        "{out}"
    );
}

#[test]
fn keeps_text_that_failed_to_parse_as_written() {
    let src = "2020-01-01 open Assets:bad  name\n  key: 1\n2020-01-02 close Assets:Bank\n";
    let out = reformat(src);
    assert!(
        out.starts_with("2020-01-01 open Assets:bad  name\n  key: 1\n"),
        "{out}"
    );
}

#[test]
fn escapes_quotes_and_backslashes() {
    let out = reformat("2020-01-01 note Assets:Bank \"say \\\"hi\\\" \\\\ ok\"\n");
    assert_eq!(
        out,
        "2020-01-01 note Assets:Bank \"say \\\"hi\\\" \\\\ ok\"\n"
    );
}

#[test]
fn an_empty_file_stays_empty() {
    assert_eq!(reformat(""), "");
}
