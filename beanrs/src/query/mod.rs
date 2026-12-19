//! The Beancount query language (BQL).
//!
//! [`query`] runs one statement over a processed [`Ledger`]:
//!
//! * `SELECT [DISTINCT] targets [FROM …] [WHERE …] [GROUP BY …] [ORDER BY …] [LIMIT n]`
//!   gives a [`Table`] of postings joined with their transactions;
//! * `JOURNAL ["regex"] [AT function] [FROM …]` and `BALANCES [AT function] [FROM …]`
//!   are shortcuts for common `SELECT` statements;
//! * `PRINT [FROM …]` gives the selected entries;
//! * `EXPLAIN statement` gives the statement as it will run.
//!
//! `FROM` filters whole entries and may open, close and clear a period;
//! `WHERE` filters postings. The module is pure: it reads only the ledger.

mod ast;
mod compile;
mod eval;
mod parser;
mod period;
mod render;
mod run;
mod value;

use std::fmt;

pub use ast::{render_statement, BinOp, Expr, From, Select, Statement, Target};
pub use parser::parse;
pub use render::{to_csv, to_text};
pub use value::{Inventory, Position, Value};

use crate::core::{Directive, Kind, Ledger};
use value::Prices;

/// A problem with a query: it does not parse, names something unknown, or
/// mixes types.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryError {
    /// What is wrong.
    pub message: String,
    /// Byte offset in the query text, when known.
    pub offset: Option<usize>,
}

impl QueryError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            offset: None,
        }
    }

    fn at(message: impl Into<String>, offset: usize) -> Self {
        Self {
            message: message.into(),
            offset: Some(offset),
        }
    }
}

impl fmt::Display for QueryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.offset {
            Some(o) => write!(f, "{} (at character {})", self.message, o + 1),
            None => write!(f, "{}", self.message),
        }
    }
}

impl std::error::Error for QueryError {}

/// Rows of values under named columns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    /// Column names: the `AS` name or the text of the expression.
    pub columns: Vec<String>,
    /// Rows, each with one value per column.
    pub rows: Vec<Vec<Value>>,
}

/// The result of a statement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Output {
    /// The result of `SELECT`, `JOURNAL` and `BALANCES`.
    Table(Table),
    /// The entries selected by `PRINT`, in date order.
    Entries(Vec<Directive>),
    /// The statement that would run, for `EXPLAIN`.
    Explain(String),
}

/// Parses and runs one statement over a ledger.
pub fn query(ledger: &Ledger, text: &str) -> Result<Output, QueryError> {
    run_statement(ledger, &parse(text)?)
}

/// Runs a parsed statement over a ledger.
pub fn run_statement(ledger: &Ledger, statement: &Statement) -> Result<Output, QueryError> {
    match statement {
        Statement::Explain(inner) => {
            let select = expand(inner);
            let text = match &select {
                Some(s) => {
                    compile::compile(s)?;
                    ast::render_select(&with_columns(s))
                }
                None => render_statement(inner),
            };
            Ok(Output::Explain(text))
        }
        Statement::Print { from } => {
            let (period, filter) = compile::compile_from(from)?;
            let entries = period_entries(ledger, &period);
            let env = env(ledger);
            let kept = run::filter_entries(&entries, &filter, &env)?;
            Ok(Output::Entries(kept.into_iter().cloned().collect()))
        }
        other => {
            let select = expand(other).expect("a select statement");
            let plan = compile::compile(&select)?;
            let entries = period_entries(ledger, &plan.period);
            let env = env(ledger);
            let kept = run::filter_entries(&entries, &plan.from, &env)?;
            Ok(Output::Table(run::run(&plan, &kept, &env)?))
        }
    }
}

fn env(ledger: &Ledger) -> eval::Env<'_> {
    let mut prices = Prices::default();
    for d in &ledger.directives {
        if let Kind::Price { currency, amount } = &d.kind {
            prices
                .0
                .insert((currency.clone(), amount.currency.clone()), amount.number);
        }
    }
    eval::Env {
        files: &ledger.files,
        prices,
    }
}

fn period_entries(ledger: &Ledger, p: &compile::Period) -> Vec<Directive> {
    let entries = ledger.directives.clone();
    if p.open.is_none() && p.close.is_none() && !p.clear {
        return entries;
    }
    period::apply(entries, &ledger.options, p.open, p.close, p.clear)
}

/// The `SELECT` statement a statement stands for, if any.
fn expand(statement: &Statement) -> Option<Select> {
    match statement {
        Statement::Select(s) => Some(s.clone()),
        Statement::Journal { account, at, from } => Some(journal(account, at, from)),
        Statement::Balances { at, from } => Some(balances(at, from)),
        _ => None,
    }
}

fn name(n: &str) -> Expr {
    Expr::Name(n.to_owned())
}

fn target(expr: Expr, alias: Option<&str>) -> Target {
    Target {
        expr,
        alias: alias.map(str::to_owned),
    }
}

fn wrap(at: &Option<String>, e: Expr) -> Expr {
    match at {
        Some(f) => Expr::Call(f.clone(), vec![e]),
        None => e,
    }
}

/// `JOURNAL` is `SELECT date, flag, payee, narration, account, position, balance`
/// over the postings whose account matches.
fn journal(account: &Option<String>, at: &Option<String>, from: &Option<From>) -> Select {
    let alias = |n| at.as_ref().map(|_| n);
    Select {
        targets: Some(vec![
            target(name("date"), None),
            target(name("flag"), None),
            target(name("payee"), None),
            target(name("narration"), None),
            target(name("account"), None),
            target(wrap(at, name("position")), alias("position")),
            target(wrap(at, name("balance")), alias("balance")),
        ]),
        from: from.clone(),
        filter: account.as_ref().map(|a| {
            Expr::Binary(
                BinOp::Match,
                Box::new(name("account")),
                Box::new(Expr::Literal(Value::Str(a.clone()))),
            )
        }),
        ..Select::default()
    }
}

/// `BALANCES` is `SELECT account, sum(position) GROUP BY account ORDER BY account`.
fn balances(at: &Option<String>, from: &Option<From>) -> Select {
    let sum = Expr::Call("sum".to_owned(), vec![name("position")]);
    Select {
        targets: Some(vec![
            target(name("account"), None),
            target(wrap(at, sum), Some("balance")),
        ]),
        from: from.clone(),
        group_by: vec![name("account")],
        order_by: vec![(name("account"), false)],
        ..Select::default()
    }
}

/// `SELECT *` written out with its columns.
fn with_columns(s: &Select) -> Select {
    let mut out = s.clone();
    if out.targets.is_none() {
        out.targets = Some(
            compile::DEFAULT_COLUMNS
                .iter()
                .map(|n| target(name(n), None))
                .collect(),
        );
    }
    out
}

/// Names of the columns available on postings (`SELECT`, `WHERE`).
pub fn columns() -> Vec<&'static str> {
    compile::COLUMNS.iter().map(|(n, _, _)| *n).collect()
}

/// Names of the columns available on whole entries (`FROM`).
pub fn entry_columns() -> Vec<&'static str> {
    compile::COLUMNS
        .iter()
        .filter(|(_, _, e)| *e)
        .map(|(n, _, _)| *n)
        .collect()
}

/// Names of the functions, aggregates included.
pub fn functions() -> Vec<&'static str> {
    let mut out: Vec<&str> = compile::FUNCTIONS.iter().map(|(n, _, _)| *n).collect();
    out.extend(["count", "first", "last", "min", "max", "sum"]);
    out
}
