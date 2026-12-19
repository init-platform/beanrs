//! Loading journals with includes through a `Source`.

mod common;

use std::path::Path;

use beanrs::core::Code;
use beanrs::loader::{expand, normalize, read_files, resolve, wildcard};
use beanrs::{load, DiskSource, MemorySource, Source};

const MAIN: &str = "\
option \"title\" \"Main\"
include \"accounts.beancount\"
include \"imports/*.beancount\"
2020-01-05 *
  Assets:Bank -10.00 EUR
  Expenses:Food
";

fn memory() -> MemorySource {
    MemorySource::new()
        .with("/j/main.beancount", MAIN)
        .with(
            "/j/accounts.beancount",
            "2020-01-01 open Assets:Bank\n2020-01-01 open Expenses:Food\n",
        )
        .with(
            "/j/imports/a.beancount",
            "2020-01-02 *\n  Assets:Bank 5.00 EUR\n  Expenses:Food\n",
        )
        .with(
            "/j/imports/b.beancount",
            "option \"title\" \"ignored\"\n2020-01-03 *\n  Assets:Bank 5.00 EUR\n  Expenses:Food\n",
        )
        .with("/j/imports/notes.txt", "not a journal")
}

#[test]
fn loads_a_journal_with_its_includes() {
    let l = load(Path::new("/j/main.beancount"), &memory());
    assert_eq!(l.diagnostics, vec![]);
    assert_eq!(
        l.files,
        [
            "/j/main.beancount",
            "/j/accounts.beancount",
            "/j/imports/a.beancount",
            "/j/imports/b.beancount"
        ]
    );
    assert_eq!(common::txns(&l).len(), 3);
}

#[test]
fn options_come_from_the_top_level_file_only() {
    let l = load(Path::new("/j/main.beancount"), &memory());
    assert_eq!(l.options.title.as_deref(), Some("Main"));
}

#[test]
fn reports_a_missing_file_and_an_empty_pattern() {
    let src = MemorySource::new().with(
        "/j/main.beancount",
        "include \"nope.beancount\"\ninclude \"x/*.bean\"\n",
    );
    let l = load(Path::new("/j/main.beancount"), &src);
    let codes: Vec<Code> = l.diagnostics.iter().map(|d| d.code).collect();
    assert_eq!(codes, vec![Code::FileNotFound, Code::FileNotFound]);
    assert!(l.diagnostics[0].message.contains("/j/nope.beancount"));
    let l = load(Path::new("/nothing.beancount"), &src);
    assert_eq!(l.diagnostics[0].code, Code::FileNotFound);
}

#[test]
fn includes_each_file_once_even_in_a_cycle() {
    let src = MemorySource::new()
        .with("/a.beancount", "include \"b.beancount\"\n")
        .with("/b.beancount", "include \"./a.beancount\"\n");
    let l = load(Path::new("/a.beancount"), &src);
    assert_eq!(l.files.len(), 2);
    assert_eq!(
        l.diagnostics.iter().map(|d| d.code).collect::<Vec<_>>(),
        vec![Code::DuplicateInclude]
    );
    assert!(!l.has_errors());
}

#[test]
fn resolves_relative_paths_against_the_including_file() {
    assert_eq!(
        resolve(Path::new("/j/sub/x.beancount"), "../y.beancount"),
        Path::new("/j/y.beancount")
    );
    assert_eq!(
        resolve(Path::new("/j/x.beancount"), "/abs/z.beancount"),
        Path::new("/abs/z.beancount")
    );
    assert_eq!(normalize(Path::new("a/./b/../c")), Path::new("a/c"));
}

#[test]
fn matches_wildcards() {
    assert!(wildcard("*.beancount", "a.beancount"));
    assert!(wildcard("20??-*.bean", "2024-01.bean"));
    assert!(!wildcard("*.beancount", "a.txt"));
    assert!(wildcard("*", ""));
    assert!(!wildcard("?", ""));
}

#[test]
fn expands_patterns_in_any_component() {
    let src = MemorySource::new()
        .with("/y/2023/a.bean", "")
        .with("/y/2024/b.bean", "")
        .with("/y/2024/c.txt", "");
    let list = |d: &Path| src.list(d).unwrap_or_default();
    let found = expand(Path::new("/y/*/*.bean"), &list);
    assert_eq!(
        found,
        [Path::new("/y/2023/a.bean"), Path::new("/y/2024/b.bean")]
    );
}

#[test]
fn reads_from_disk() {
    let dir = std::env::temp_dir().join(format!("beanrs-test-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("inc")).unwrap();
    std::fs::write(dir.join("main.beancount"), "include \"inc/*.beancount\"\n").unwrap();
    std::fs::write(dir.join("inc/a.beancount"), "2020-01-01 open Assets:Cash\n").unwrap();
    let (files, problems) = read_files(&dir.join("main.beancount"), &DiskSource);
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(problems, vec![]);
    assert_eq!(files.len(), 2);
}

#[test]
fn documents_option_finds_dated_files_under_account_folders() {
    let main = "\
option \"documents\" \"stmts\"
option \"documents\" \"/archive\"
2014-01-01 open Liabilities:CreditCard
2014-01-01 open Assets:Bank
2014-05-01 document Assets:Bank \"/j/stmts/Assets/Bank/2014-05-01.listed.pdf\"
";
    let source = MemorySource::new()
        .with("/j/main.beancount", main)
        .with(
            "/j/stmts/Liabilities/CreditCard/2014-04-27.apr-2014.pdf",
            "",
        )
        .with("/j/stmts/Liabilities/CreditCard/notes.txt", "")
        .with("/j/stmts/Assets/Bank/2014-05-01.listed.pdf", "")
        .with("/j/stmts/Assets/Unknown/2014-05-02.x.pdf", "")
        .with("/j/stmts/Misc/2014-05-03.x.pdf", "")
        .with("/archive/Assets/Bank/2015-01-31.jan.pdf", "");
    let l = load(Path::new("/j/main.beancount"), &source);
    assert_eq!(l.diagnostics, vec![]);
    let docs: Vec<String> = l
        .directives
        .iter()
        .filter_map(|d| match &d.kind {
            beanrs::core::Kind::Document { account, path, .. } => {
                Some(format!("{} {account} {path}", d.date))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        docs,
        vec![
            "2014-04-27 Liabilities:CreditCard /j/stmts/Liabilities/CreditCard/2014-04-27.apr-2014.pdf",
            "2014-05-01 Assets:Bank /j/stmts/Assets/Bank/2014-05-01.listed.pdf",
            "2015-01-31 Assets:Bank /archive/Assets/Bank/2015-01-31.jan.pdf",
        ]
    );
}

#[test]
fn a_document_entry_must_name_an_existing_file() {
    let main = "2014-01-01 open Assets:Bank\n2014-02-01 document Assets:Bank \"docs/feb.pdf\"\n2014-03-01 document Assets:Bank \"docs/mar.pdf\"\n";
    let source = MemorySource::new()
        .with("/j/main.beancount", main)
        .with("/j/docs/feb.pdf", "");
    let l = load(Path::new("/j/main.beancount"), &source);
    assert_eq!(
        l.diagnostics
            .iter()
            .map(|d| (d.code, d.message.as_str()))
            .collect::<Vec<_>>(),
        vec![(
            Code::DocumentNotFound,
            "document /j/docs/mar.pdf does not exist"
        )]
    );
}
