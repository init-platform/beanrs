//! The syntax tree of one Beancount file, as written.
//!
//! Nothing here is interpolated or booked: an amount may be missing, a cost
//! may be partly given. The `core` module turns these into complete values.

use chrono::NaiveDate;
use rust_decimal::Decimal;

use super::names::{Account, Currency, Flag, Link, Tag};
use super::Span;

/// A calendar date.
pub type Date = NaiveDate;

/// An arithmetic expression over decimal numbers: `( ) * / - +`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expr {
    /// A literal number, keeping its written scale (`10.00` stays `10.00`).
    Number(Decimal),
    /// `-x`.
    Neg(Box<Expr>),
    /// `+x`.
    Pos(Box<Expr>),
    /// `a + b`, `a - b`, `a * b` or `a / b`.
    Binary(Box<Expr>, BinaryOp, Box<Expr>),
    /// `(x)`.
    Group(Box<Expr>),
}

/// An arithmetic operator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOp {
    /// `+`
    Add,
    /// `-`
    Sub,
    /// `*`
    Mul,
    /// `/`
    Div,
}

impl BinaryOp {
    /// The operator symbol.
    pub fn symbol(self) -> char {
        match self {
            BinaryOp::Add => '+',
            BinaryOp::Sub => '-',
            BinaryOp::Mul => '*',
            BinaryOp::Div => '/',
        }
    }
}

impl Expr {
    /// Computes the value; `None` on division by zero or overflow.
    pub fn evaluate(&self) -> Option<Decimal> {
        match self {
            Expr::Number(n) => Some(*n),
            Expr::Neg(e) => e.evaluate().map(|v| -v),
            Expr::Pos(e) | Expr::Group(e) => e.evaluate(),
            Expr::Binary(a, op, b) => apply(a.evaluate()?, *op, b.evaluate()?),
        }
    }
}

fn apply(a: Decimal, op: BinaryOp, b: Decimal) -> Option<Decimal> {
    match op {
        BinaryOp::Add => a.checked_add(b),
        BinaryOp::Sub => a.checked_sub(b),
        BinaryOp::Mul => a.checked_mul(b),
        BinaryOp::Div => a.checked_div(b),
    }
}

/// A number and a currency where either may be left out.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AmountSpec {
    /// The number, if written.
    pub number: Option<Expr>,
    /// The currency, if written.
    pub currency: Option<Currency>,
}

/// The `{...}` or `{{...}}` part of a posting.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CostSpec {
    /// Written with double braces: the number is the total cost.
    pub total_braces: bool,
    /// Number before `#`, or the only number. In `{{...}}` it is the total.
    pub number: Option<Expr>,
    /// Number after `#`: the total part of a compound cost.
    pub number_total: Option<Expr>,
    /// Cost currency.
    pub currency: Option<Currency>,
    /// Lot date.
    pub date: Option<Date>,
    /// Lot label.
    pub label: Option<String>,
    /// `*`: merge the lots of this commodity.
    pub merge: bool,
}

/// The `@ ...` or `@@ ...` part of a posting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriceSpec {
    /// Written as `@@`: the amount is the total price, not per unit.
    pub total: bool,
    /// The price.
    pub amount: AmountSpec,
}

/// Comments attached to a line inside a directive.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Comments {
    /// Whole comment lines written just before the line, each starting with `;`.
    pub before: Vec<String>,
    /// A comment at the end of the line, starting with `;`.
    pub trailing: Option<String>,
}

/// A value of a metadata entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MetaValue {
    /// The key was written without a value.
    Empty,
    /// A string.
    String(String),
    /// An account name.
    Account(Account),
    /// A currency name.
    Currency(Currency),
    /// A date.
    Date(Date),
    /// A tag.
    Tag(Tag),
    /// A link.
    Link(Link),
    /// `TRUE` or `FALSE`.
    Bool(bool),
    /// A number.
    Number(Expr),
    /// A number with a currency.
    Amount(Expr, Currency),
}

/// One `key: value` line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetaEntry {
    /// The key.
    pub key: String,
    /// The value.
    pub value: MetaValue,
    /// Comments around the line.
    pub comments: Comments,
    /// Position of the line.
    pub span: Span,
}

/// One leg of a transaction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Posting {
    /// Optional posting flag.
    pub flag: Option<Flag>,
    /// The account.
    pub account: Account,
    /// The units; `None` when the amount is left for interpolation.
    pub units: Option<AmountSpec>,
    /// The cost, if any.
    pub cost: Option<CostSpec>,
    /// The price, if any.
    pub price: Option<PriceSpec>,
    /// Metadata of the posting.
    pub meta: Vec<MetaEntry>,
    /// Comments around the posting line.
    pub comments: Comments,
    /// Position of the posting line.
    pub span: Span,
}

/// A transaction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transaction {
    /// The flag; `*` when written with the `txn` keyword.
    pub flag: Flag,
    /// Written with the `txn` keyword instead of a flag.
    pub txn_keyword: bool,
    /// Payee, when two strings are written.
    pub payee: Option<String>,
    /// Narration, when at least one string is written.
    pub narration: Option<String>,
    /// Tags written on the transaction line.
    pub tags: Vec<Tag>,
    /// Links written on the transaction line.
    pub links: Vec<Link>,
    /// The postings.
    pub postings: Vec<Posting>,
}

/// A booking method of an account.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Booking {
    /// An ambiguous reduction is an error (the default).
    Strict,
    /// No lot matching; lots of any cost are accepted.
    None,
    /// Reduce the oldest lots first.
    Fifo,
    /// Reduce the youngest lots first.
    Lifo,
    /// Merge lots at their average cost.
    Average,
}

impl Booking {
    /// Reads a booking method name such as `"FIFO"`.
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "STRICT" => Some(Booking::Strict),
            "NONE" => Some(Booking::None),
            "FIFO" => Some(Booking::Fifo),
            "LIFO" => Some(Booking::Lifo),
            "AVERAGE" => Some(Booking::Average),
            _ => None,
        }
    }

    /// The name as written in a journal.
    pub fn name(self) -> &'static str {
        match self {
            Booking::Strict => "STRICT",
            Booking::None => "NONE",
            Booking::Fifo => "FIFO",
            Booking::Lifo => "LIFO",
            Booking::Average => "AVERAGE",
        }
    }
}

/// A value of a `custom` directive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CustomValue {
    /// A string.
    String(String),
    /// A date.
    Date(Date),
    /// `TRUE` or `FALSE`.
    Bool(bool),
    /// An account.
    Account(Account),
    /// A number.
    Number(Expr),
    /// A number with a currency.
    Amount(Expr, Currency),
}

/// What a dated directive says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DatedKind {
    /// `open Account [Currency,...] ["Booking"]`
    Open {
        /// The account.
        account: Account,
        /// Allowed currencies; empty means any.
        currencies: Vec<Currency>,
        /// Booking method of the account.
        booking: Option<Booking>,
    },
    /// `close Account`
    Close {
        /// The account.
        account: Account,
    },
    /// `commodity Currency`
    Commodity {
        /// The currency.
        currency: Currency,
    },
    /// `balance Account Number [~ Tolerance] Currency`
    Balance {
        /// The account.
        account: Account,
        /// Expected number of units.
        number: Expr,
        /// Local tolerance.
        tolerance: Option<Expr>,
        /// The currency.
        currency: Currency,
    },
    /// `pad Account SourceAccount`
    Pad {
        /// Account to fill.
        account: Account,
        /// Where the money comes from.
        source: Account,
    },
    /// `note Account "text"`
    Note {
        /// The account.
        account: Account,
        /// The text.
        text: String,
    },
    /// `document Account "path"`
    Document {
        /// The account.
        account: Account,
        /// Path to the file.
        path: String,
        /// Tags.
        tags: Vec<Tag>,
        /// Links.
        links: Vec<Link>,
    },
    /// `price Currency Number QuoteCurrency`
    Price {
        /// Commodity being priced.
        currency: Currency,
        /// Price of one unit.
        number: Expr,
        /// Currency of the price.
        quote: Currency,
    },
    /// `event "name" "value"`
    Event {
        /// Event type.
        name: String,
        /// New value.
        value: String,
    },
    /// `query "name" "sql"`
    Query {
        /// Query name.
        name: String,
        /// The query text.
        sql: String,
    },
    /// `custom "type" values...`
    Custom {
        /// Directive type name.
        name: String,
        /// Values.
        values: Vec<CustomValue>,
    },
    /// A transaction.
    Transaction(Transaction),
}

/// A directive with a date.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dated {
    /// The date.
    pub date: Date,
    /// What it says.
    pub kind: DatedKind,
    /// Metadata.
    pub meta: Vec<MetaEntry>,
    /// Comment at the end of the first line.
    pub comment: Option<String>,
    /// Indented comment lines after the last line of the directive.
    pub tail_comments: Vec<String>,
}

/// A directive without a date.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Undated {
    /// `option "name" "value"`
    Option {
        /// Option name.
        name: String,
        /// Option value.
        value: String,
    },
    /// `plugin "name" ["config"]`
    Plugin {
        /// Plugin name.
        name: String,
        /// Configuration string.
        config: Option<String>,
    },
    /// `include "path"`
    Include {
        /// Path, relative to the including file.
        path: String,
    },
    /// `pushtag #tag`
    PushTag(Tag),
    /// `poptag #tag`
    PopTag(Tag),
}

/// One top-level piece of a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ItemKind {
    /// A directive with a date.
    Dated(Box<Dated>),
    /// A directive without a date, with its trailing comment.
    Undated(Undated, Option<String>),
    /// An empty line.
    Blank,
    /// A comment line, as written.
    Comment(String),
    /// A line that is not Beancount and is ignored, such as an org-mode heading.
    Ignored(String),
    /// Text that failed to parse, kept as written; a diagnostic explains why.
    Invalid(String),
}

/// A top-level item with its position.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// What it is.
    pub kind: ItemKind,
    /// Its position, without the final line break.
    pub span: Span,
}
