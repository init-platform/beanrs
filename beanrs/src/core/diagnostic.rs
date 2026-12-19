//! Problems found while processing a journal, with their place in the source.

use crate::syntax::{self, Span};

/// Index of a file in the list given to [`crate::core::process`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct FileId(pub usize);

/// A place in one of the processed files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Location {
    /// The file.
    pub file: FileId,
    /// The bytes in that file.
    pub span: Span,
}

/// How serious a problem is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Severity {
    /// The journal is still correct, but something looks odd.
    Warning,
    /// The journal is wrong; the directive concerned was skipped or is invalid.
    Error,
}

/// What kind of problem a [`Diagnostic`] reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Code {
    /// A problem found while reading the text.
    Syntax(syntax::Code),
    /// An option name that is not known.
    UnknownOption,
    /// An option value that cannot be used.
    InvalidOption,
    /// An option with a newer name.
    DeprecatedOption,
    /// An account whose first component is not one of the five account types.
    InvalidAccountRoot,
    /// An amount expression without a value, such as a division by zero.
    InvalidNumber,
    /// A `pushtag` without a matching `poptag`, or the other way round.
    UnbalancedTagStack,
    /// A transaction whose weights do not sum to zero.
    Unbalanced,
    /// More than one missing number in a transaction, or one that cannot be found.
    CannotInterpolate,
    /// A posting without a currency that cannot be inferred.
    MissingCurrency,
    /// A negative cost or price.
    NegativeCost,
    /// A reduction that matches no lot.
    NoMatchingLot,
    /// A reduction that matches several lots under the `STRICT` method.
    AmbiguousMatch,
    /// A reduction larger than the lots it matches.
    NotEnoughUnits,
    /// An account would hold a negative number of units at cost.
    NegativeAtCost,
    /// A `balance` assertion that does not hold.
    BalanceFailed,
    /// A `pad` that never inserted anything.
    UnusedPad,
    /// An account used without an `open` directive.
    UnknownAccount,
    /// An account used before its `open` date.
    UsedBeforeOpen,
    /// An account used on or after its `close` date.
    UsedAfterClose,
    /// An account opened twice.
    DuplicateOpen,
    /// An account closed twice.
    DuplicateClose,
    /// A commodity declared twice.
    DuplicateCommodity,
    /// A posting in a currency that the account does not allow.
    DisallowedCurrency,
    /// A file that cannot be read, or an include that matches no file.
    FileNotFound,
    /// A file included more than once; later includes are skipped.
    DuplicateInclude,
    /// A plugin name that is not registered (Python plugins are not supported).
    UnknownPlugin,
    /// A plugin configuration that cannot be used.
    InvalidPluginConfig,
    /// The same directive written twice (`noduplicates`).
    DuplicateEntry,
    /// Sale proceeds that disagree with the prices (`sellgains`).
    SaleProceeds,
    /// An account holding more than one commodity (`onecommodity`).
    MultipleCommodities,
    /// A currency used without a `commodity` directive (`check_commodity`).
    UndeclaredCommodity,
    /// A posting to an account that has sub-accounts (`leafonly`).
    PostingToParent,
    /// An account opened but never used (`nounused`).
    UnusedAccount,
    /// Two different prices for one pair on one day (`unique_prices`).
    DuplicatePrice,
    /// A currency held both at cost and without cost (`coherent_cost`).
    IncoherentCost,
}

impl Code {
    /// The stable textual code, for example `core/unbalanced`.
    pub fn as_str(self) -> &'static str {
        match self {
            Code::Syntax(code) => code.as_str(),
            Code::UnknownOption => "options/unknown",
            Code::InvalidOption => "options/invalid-value",
            Code::DeprecatedOption => "options/deprecated",
            Code::InvalidAccountRoot => "core/invalid-account-root",
            Code::InvalidNumber => "core/invalid-number",
            Code::UnbalancedTagStack => "core/unbalanced-tag-stack",
            Code::Unbalanced => "core/unbalanced",
            Code::CannotInterpolate => "core/cannot-interpolate",
            Code::MissingCurrency => "core/missing-currency",
            Code::NegativeCost => "core/negative-cost",
            Code::NoMatchingLot => "booking/no-matching-lot",
            Code::AmbiguousMatch => "booking/ambiguous-match",
            Code::NotEnoughUnits => "booking/not-enough-units",
            Code::NegativeAtCost => "booking/negative-at-cost",
            Code::BalanceFailed => "balance/failed",
            Code::UnusedPad => "balance/unused-pad",
            Code::UnknownAccount => "accounts/unknown",
            Code::UsedBeforeOpen => "accounts/used-before-open",
            Code::UsedAfterClose => "accounts/used-after-close",
            Code::DuplicateOpen => "accounts/duplicate-open",
            Code::DuplicateClose => "accounts/duplicate-close",
            Code::DuplicateCommodity => "commodities/duplicate",
            Code::DisallowedCurrency => "accounts/disallowed-currency",
            Code::FileNotFound => "loader/file-not-found",
            Code::DuplicateInclude => "loader/duplicate-include",
            Code::UnknownPlugin => "plugins/unknown",
            Code::InvalidPluginConfig => "plugins/invalid-config",
            Code::DuplicateEntry => "plugins/noduplicates",
            Code::SaleProceeds => "plugins/sellgains",
            Code::MultipleCommodities => "plugins/onecommodity",
            Code::UndeclaredCommodity => "plugins/check_commodity",
            Code::PostingToParent => "plugins/leafonly",
            Code::UnusedAccount => "plugins/nounused",
            Code::DuplicatePrice => "plugins/unique_prices",
            Code::IncoherentCost => "plugins/coherent_cost",
        }
    }

    /// How serious problems of this kind are.
    pub fn severity(self) -> Severity {
        match self {
            Code::UnknownOption
            | Code::DeprecatedOption
            | Code::UnbalancedTagStack
            | Code::DuplicateInclude
            | Code::UnknownPlugin
            | Code::UnusedAccount => Severity::Warning,
            _ => Severity::Error,
        }
    }
}

/// A problem with its place in the source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    /// Kind of problem.
    pub code: Code,
    /// Human-readable explanation.
    pub message: String,
    /// Where it is.
    pub location: Location,
}

impl Diagnostic {
    /// Creates a diagnostic.
    pub fn new(code: Code, message: impl Into<String>, location: Location) -> Self {
        Self {
            code,
            message: message.into(),
            location,
        }
    }

    /// How serious it is.
    pub fn severity(&self) -> Severity {
        self.code.severity()
    }

    /// Wraps a syntax diagnostic of file `file`.
    pub fn from_syntax(file: FileId, d: &syntax::Diagnostic) -> Self {
        let location = Location { file, span: d.span };
        Self::new(Code::Syntax(d.code), d.message.clone(), location)
    }
}
