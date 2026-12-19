//! The meaning of a journal: options, booking, padding, balance checks and
//! account rules.
//!
//! [`process`] runs every step on parsed files given in load order (the
//! top-level file first). The steps are also public so that the loader can
//! run plugins between booking and the final checks.

mod amount;
mod balance;
mod booking;
mod diagnostic;
mod directive;
mod inventory;
mod lower;
mod options;
mod print;
mod reduce;
mod tolerance;
mod validate;

pub use amount::Amount;
pub use balance::pad_and_balance;
pub use booking::book;
pub use diagnostic::{Code, Diagnostic, FileId, Location, Severity};
pub use directive::{Cost, CustomValue, Directive, Kind, Meta, MetaValue, Posting, Transaction};
pub use inventory::{Inventory, Lot};
pub use lower::{lower, CostDraft, Draft, DraftPosting, Entry, PriceDraft, SourceFile};
pub use options::{read_options, OptionLine, Options, PluginMode};
pub use print::{cost_text, print, print_directive};
pub use tolerance::{balance_tolerance, last_digit, Tolerances};
pub use validate::validate;

use crate::syntax::{ItemKind, Undated};

/// A processed journal.
#[derive(Debug, Clone)]
pub struct Ledger {
    /// Complete directives in date order.
    pub directives: Vec<Directive>,
    /// The options of the top-level file.
    pub options: Options,
    /// Every problem found, syntax problems first.
    pub diagnostics: Vec<Diagnostic>,
    /// Names of the files, indexed by [`FileId`].
    pub files: Vec<String>,
}

impl Ledger {
    /// Whether any problem is an error (not just a warning).
    pub fn has_errors(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|d| d.severity() == Severity::Error)
    }
}

/// Reads the options of the top-level file (the first one).
pub fn options_of(files: &[SourceFile]) -> (Options, Vec<Diagnostic>) {
    let Some(top) = files.first() else {
        return (Options::default(), Vec::new());
    };
    let lines = top.syntax.items.iter().filter_map(|item| match &item.kind {
        ItemKind::Undated(Undated::Option { name, value }, _) => Some(OptionLine {
            name,
            value,
            location: Location {
                file: FileId(0),
                span: item.span,
            },
        }),
        _ => None,
    });
    read_options(lines)
}

/// Sorts entries by date, then by their rank within the day, keeping file order otherwise.
pub fn sort_entries(entries: &mut [Entry]) {
    entries.sort_by_key(|e| (e.date(), e.day_rank()));
}

/// Sorts directives by date, then by their rank within the day, keeping order otherwise.
pub fn sort_directives(directives: &mut [Directive]) {
    directives.sort_by_key(|d| (d.date, d.kind.day_rank()));
}

/// Parses nothing and reads no files: turns parsed files into a booked ledger
/// without the final checks (padding, balances, account rules).
pub fn prepare(files: &[SourceFile]) -> Ledger {
    let mut diagnostics: Vec<Diagnostic> = files
        .iter()
        .enumerate()
        .flat_map(|(i, f)| {
            f.syntax
                .diagnostics
                .iter()
                .map(move |d| Diagnostic::from_syntax(FileId(i), d))
        })
        .collect();
    let (options, problems) = options_of(files);
    diagnostics.extend(problems);
    let (mut entries, problems) = lower(files, &options);
    diagnostics.extend(problems);
    sort_entries(&mut entries);
    let (directives, problems) = book(entries, &options);
    diagnostics.extend(problems);
    Ledger {
        directives,
        options,
        diagnostics,
        files: files.iter().map(|f| f.name.clone()).collect(),
    }
}

/// Runs the final checks on a prepared ledger: padding, balance assertions,
/// account and commodity rules.
pub fn check(mut ledger: Ledger) -> Ledger {
    sort_directives(&mut ledger.directives);
    let (directives, problems) = pad_and_balance(ledger.directives, &ledger.options);
    ledger.diagnostics.extend(problems);
    ledger.diagnostics.extend(validate(&directives));
    ledger.directives = directives;
    ledger
}

/// Every step without plugins: [`prepare`] then [`check`].
pub fn process(files: &[SourceFile]) -> Ledger {
    check(prepare(files))
}
