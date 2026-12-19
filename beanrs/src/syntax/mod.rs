//! Reading and printing Beancount text.
//!
//! [`parse`] turns the text of one file into a [`SyntaxFile`]: top-level
//! items in file order, each with its [`Span`], plus [`Diagnostic`]s for the
//! parts that could not be read. [`format`] prints a [`SyntaxFile`] back in a
//! canonical layout without losing comments or unparsed text.
//!
//! Includes are not followed here; see the `loader` module.

mod ast;
mod body;
mod diagnostic;
mod directive;
mod format;
mod names;
mod parser;
mod posting;
mod scanner;
mod span;
mod tokens;
mod values;

pub use ast::{
    AmountSpec, BinaryOp, Booking, Comments, CostSpec, CustomValue, Date, Dated, DatedKind, Expr,
    Item, ItemKind, MetaEntry, MetaValue, Posting, PriceSpec, Transaction, Undated,
};
pub use diagnostic::{Code, Diagnostic};
pub use format::{format, render_expr};
pub use names::{Account, Currency, Flag, Link, Tag, MAX_CURRENCY_LEN};
pub use parser::parse;
pub use span::{LineCol, LineIndex, Span};

/// The result of parsing one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyntaxFile {
    /// Top-level items in file order.
    pub items: Vec<Item>,
    /// Problems found while parsing, in file order.
    pub diagnostics: Vec<Diagnostic>,
}

impl SyntaxFile {
    /// The dated directives, in file order.
    pub fn dated(&self) -> impl Iterator<Item = &Dated> {
        self.items.iter().filter_map(|item| match &item.kind {
            ItemKind::Dated(d) => Some(d.as_ref()),
            _ => None,
        })
    }

    /// The undated directives (`option`, `plugin`, `include`, `pushtag`, `poptag`), in file order.
    pub fn undated(&self) -> impl Iterator<Item = &Undated> {
        self.items.iter().filter_map(|item| match &item.kind {
            ItemKind::Undated(u, _) => Some(u),
            _ => None,
        })
    }
}
