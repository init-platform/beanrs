//! Complete directives: every number is computed, every posting is booked.

use rust_decimal::Decimal;

use super::amount::Amount;
use super::diagnostic::Location;
use crate::syntax::{Account, Booking, Currency, Date, Flag, Link, Tag};

/// A metadata value with numbers computed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MetaValue {
    /// The key was written without a value.
    Empty,
    /// A string.
    String(String),
    /// An account.
    Account(Account),
    /// A currency.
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
    Number(Decimal),
    /// An amount.
    Amount(Amount),
}

/// Metadata entries in the order written. For a repeated key only the first counts.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Meta(pub Vec<(String, MetaValue)>);

impl Meta {
    /// The first value of `key`.
    pub fn get(&self, key: &str) -> Option<&MetaValue> {
        self.0.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    /// The first value of `key` when it is a string.
    pub fn get_str(&self, key: &str) -> Option<&str> {
        match self.get(key)? {
            MetaValue::String(s) => Some(s),
            _ => None,
        }
    }
}

/// The acquisition details of a lot.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Cost {
    /// Cost of one unit.
    pub number: Decimal,
    /// Currency of the cost.
    pub currency: Currency,
    /// Date the lot was acquired.
    pub date: Date,
    /// Optional label of the lot.
    pub label: Option<String>,
}

/// A booked posting: units always known; a reduction points at one lot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Posting {
    /// The account.
    pub account: Account,
    /// Units added to (positive) or removed from (negative) the account.
    pub units: Amount,
    /// The lot, for units held at cost.
    pub cost: Option<Cost>,
    /// Price per unit, if written.
    pub price: Option<Amount>,
    /// Optional posting flag.
    pub flag: Option<Flag>,
    /// Metadata.
    pub meta: Meta,
    /// Where the posting was written.
    pub location: Location,
}

impl Posting {
    /// The weight used to balance the transaction: cost if any, else price, else units.
    pub fn weight(&self) -> Amount {
        match (&self.cost, &self.price) {
            (Some(cost), _) => Amount::new(self.units.number * cost.number, cost.currency.clone()),
            (None, Some(price)) => {
                Amount::new(self.units.number * price.number, price.currency.clone())
            }
            (None, None) => self.units.clone(),
        }
    }
}

/// A balanced transaction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transaction {
    /// The flag.
    pub flag: Flag,
    /// Payee.
    pub payee: Option<String>,
    /// Narration.
    pub narration: Option<String>,
    /// Tags, including those from `pushtag`.
    pub tags: Vec<Tag>,
    /// Links.
    pub links: Vec<Link>,
    /// Booked postings.
    pub postings: Vec<Posting>,
}

/// A value of a `custom` directive with numbers computed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CustomValue {
    /// A string.
    String(String),
    /// A date.
    Date(Date),
    /// A boolean.
    Bool(bool),
    /// An account.
    Account(Account),
    /// A number.
    Number(Decimal),
    /// An amount.
    Amount(Amount),
}

/// What a directive says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    /// Opens an account.
    Open {
        /// The account.
        account: Account,
        /// Allowed currencies; empty means any.
        currencies: Vec<Currency>,
        /// Booking method written on the directive.
        booking: Option<Booking>,
    },
    /// Closes an account.
    Close {
        /// The account.
        account: Account,
    },
    /// Declares a commodity.
    Commodity {
        /// The currency.
        currency: Currency,
    },
    /// Asserts the balance of an account at the start of the day.
    Balance {
        /// The account (its sub-accounts are included).
        account: Account,
        /// Expected units.
        amount: Amount,
        /// Explicit tolerance.
        tolerance: Option<Decimal>,
    },
    /// Fills an account up to its next balance assertion.
    Pad {
        /// The account to fill.
        account: Account,
        /// Where the money comes from.
        source: Account,
    },
    /// A dated note on an account.
    Note {
        /// The account.
        account: Account,
        /// The text.
        text: String,
    },
    /// A document attached to an account.
    Document {
        /// The account.
        account: Account,
        /// The file path.
        path: String,
        /// Tags.
        tags: Vec<Tag>,
        /// Links.
        links: Vec<Link>,
    },
    /// A price of a commodity.
    Price {
        /// The commodity.
        currency: Currency,
        /// Price of one unit.
        amount: Amount,
    },
    /// A value of an event.
    Event {
        /// Event type.
        name: String,
        /// New value.
        value: String,
    },
    /// A named query.
    Query {
        /// Name.
        name: String,
        /// Query text.
        sql: String,
    },
    /// A custom directive.
    Custom {
        /// Type name.
        name: String,
        /// Values.
        values: Vec<CustomValue>,
    },
    /// A transaction.
    Transaction(Transaction),
}

impl Kind {
    /// Rank of the directive among those of the same date.
    ///
    /// Opens first, then pads and balances (which hold at the start of the
    /// day), then everything else, then documents and closes.
    pub fn day_rank(&self) -> u8 {
        match self {
            Kind::Open { .. } => 0,
            Kind::Commodity { .. } => 1,
            Kind::Pad { .. } => 2,
            Kind::Balance { .. } => 3,
            Kind::Document { .. } => 5,
            Kind::Close { .. } => 6,
            _ => 4,
        }
    }
}

/// A complete directive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Directive {
    /// The date.
    pub date: Date,
    /// What it says.
    pub kind: Kind,
    /// Metadata.
    pub meta: Meta,
    /// Where it was written; generated directives point at their origin.
    pub location: Location,
}
