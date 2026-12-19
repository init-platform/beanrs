//! Problems found in a journal, reported as values.

use super::Span;

/// What kind of problem a [`Diagnostic`] reports.
///
/// Codes are stable strings of the form `area/name`, see [`Code::as_str`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Code {
    /// A token other than the expected one.
    UnexpectedToken,
    /// A line at column 0 that starts like a directive but is not one.
    UnknownDirective,
    /// A date that does not exist or is malformed.
    InvalidDate,
    /// An account name that breaks the naming rules.
    InvalidAccount,
    /// A currency name that breaks the naming rules.
    InvalidCurrency,
    /// A number or arithmetic expression that cannot be read or computed.
    InvalidNumber,
    /// A string without its closing quote.
    UnterminatedString,
    /// A booking method name that is not known.
    UnknownBooking,
    /// An indented line that does not belong to any directive.
    StrayIndentedLine,
}

impl Code {
    /// The stable textual code, for example `syntax/invalid-date`.
    pub fn as_str(self) -> &'static str {
        match self {
            Code::UnexpectedToken => "syntax/unexpected-token",
            Code::UnknownDirective => "syntax/unknown-directive",
            Code::InvalidDate => "syntax/invalid-date",
            Code::InvalidAccount => "syntax/invalid-account",
            Code::InvalidCurrency => "syntax/invalid-currency",
            Code::InvalidNumber => "syntax/invalid-number",
            Code::UnterminatedString => "syntax/unterminated-string",
            Code::UnknownBooking => "syntax/unknown-booking",
            Code::StrayIndentedLine => "syntax/stray-indented-line",
        }
    }
}

/// A problem with its position in the source text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    /// Kind of problem.
    pub code: Code,
    /// Human-readable explanation.
    pub message: String,
    /// Where the problem is.
    pub span: Span,
}

impl Diagnostic {
    pub(crate) fn new(code: Code, message: impl Into<String>, span: Span) -> Self {
        Self {
            code,
            message: message.into(),
            span,
        }
    }
}
