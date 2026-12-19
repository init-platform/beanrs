//! Prints the problems and the balances of a journal:
//! `cargo run --example balances -- main.beancount`.

use std::path::Path;

use beanrs::query::{to_text, Output};
use beanrs::{load, query, DiskSource};

fn main() {
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "main.beancount".into());
    let ledger = load(Path::new(&path), &DiskSource);
    for d in &ledger.diagnostics {
        eprintln!("{}: {}", d.code.as_str(), d.message);
    }
    if let Ok(Output::Table(t)) = query(&ledger, "BALANCES") {
        print!("{}", to_text(&t));
    }
}
