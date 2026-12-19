//! Validated names: accounts, currencies, tags, links, flags and metadata keys.

use std::fmt;

/// Longest allowed currency name, in characters.
pub const MAX_CURRENCY_LEN: usize = 24;

/// An account name such as `Assets:US:BofA:Checking`.
///
/// It has at least two components separated by `:`. Every component starts
/// with an uppercase letter or a digit and continues with letters, digits or
/// `-`. Whether the first component is one of the five account types depends
/// on the options of a journal, so it is checked later, not here.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Account(String);

impl Account {
    /// Checks the naming rules and wraps the name.
    pub fn parse(name: &str) -> Option<Self> {
        let mut parts = name.split(':');
        let root_ok = parts.next().is_some_and(is_root_component);
        let rest: Vec<&str> = parts.collect();
        let ok = root_ok && !rest.is_empty() && rest.iter().all(|p| is_component(p));
        ok.then(|| Self(name.to_owned()))
    }

    /// The full name.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The first component, the account type, such as `Assets`.
    pub fn root(&self) -> &str {
        self.0.split(':').next().unwrap_or_default()
    }

    /// The components of the name, from the root down.
    pub fn components(&self) -> impl Iterator<Item = &str> {
        self.0.split(':')
    }

    /// The parent account, or `None` for an account with two components.
    pub fn parent(&self) -> Option<Account> {
        let (parent, _) = self.0.rsplit_once(':')?;
        parent.contains(':').then(|| Self(parent.to_owned()))
    }

    /// Whether `self` is `other` or one of its descendants.
    pub fn is_within(&self, other: &str) -> bool {
        self.0 == other
            || self
                .0
                .strip_prefix(other)
                .is_some_and(|rest| rest.starts_with(':'))
    }
}

fn is_root_component(part: &str) -> bool {
    part.chars().next().is_some_and(char::is_uppercase) && is_component(part)
}

fn is_component(part: &str) -> bool {
    let mut chars = part.chars();
    let first_ok = chars
        .next()
        .is_some_and(|c| c.is_uppercase() || c.is_ascii_digit());
    first_ok && chars.all(|c| c.is_alphanumeric() || c == '-')
}

/// A currency or commodity name such as `USD`, `HOOL` or `VACHR`.
///
/// Up to 24 characters; starts with an uppercase letter; ends with an
/// uppercase letter or a digit; inside only uppercase letters, digits and
/// `'`, `.`, `_`, `-`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Currency(String);

impl Currency {
    /// Checks the naming rules and wraps the name.
    pub fn parse(name: &str) -> Option<Self> {
        let count = name.chars().count();
        let first_ok = name.chars().next().is_some_and(|c| c.is_ascii_uppercase());
        let last_ok = name
            .chars()
            .last()
            .is_some_and(|c| c.is_ascii_uppercase() || c.is_ascii_digit());
        let inner_ok = name.chars().all(is_currency_char);
        let ok = count <= MAX_CURRENCY_LEN && first_ok && last_ok && inner_ok;
        ok.then(|| Self(name.to_owned()))
    }

    /// The name.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn is_currency_char(c: char) -> bool {
    c.is_ascii_uppercase() || c.is_ascii_digit() || matches!(c, '\'' | '.' | '_' | '-')
}

/// Characters allowed in tag and link names.
pub(crate) fn is_tag_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '-' | '_' | '/' | '.')
}

/// A tag such as `#berlin-trip-2014`, stored without `#`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Tag(String);

impl Tag {
    /// Wraps a tag name (without `#`) if it is not empty and has only allowed characters.
    pub fn parse(name: &str) -> Option<Self> {
        let ok = !name.is_empty() && name.chars().all(is_tag_char);
        ok.then(|| Self(name.to_owned()))
    }

    /// The name without `#`.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A link such as `^invoice-17`, stored without `^`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Link(String);

impl Link {
    /// Wraps a link name (without `^`) if it is not empty and has only allowed characters.
    pub fn parse(name: &str) -> Option<Self> {
        let ok = !name.is_empty() && name.chars().all(is_tag_char);
        ok.then(|| Self(name.to_owned()))
    }

    /// The name without `^`.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A single-character flag of a transaction or a posting, such as `*` or `!`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Flag(char);

impl Flag {
    /// The flag of a completed transaction, also given by the `txn` keyword.
    pub const OK: Flag = Flag('*');
    /// The flag of a transaction that needs attention.
    pub const WARNING: Flag = Flag('!');
    /// The flag of transactions inserted by `pad`.
    pub const PADDING: Flag = Flag('P');

    /// Accepts `*`, `!`, `&`, `#`, `?`, `%` and the uppercase letters A to Z.
    pub fn parse(c: char) -> Option<Self> {
        let ok = matches!(c, '*' | '!' | '&' | '#' | '?' | '%') || c.is_ascii_uppercase();
        ok.then_some(Self(c))
    }

    /// The flag character.
    pub fn as_char(self) -> char {
        self.0
    }
}

/// A metadata key: starts with a lowercase ASCII letter, continues with
/// letters, digits, `-` or `_`.
pub(crate) fn is_meta_key(key: &str) -> bool {
    let mut chars = key.chars();
    let first_ok = chars.next().is_some_and(|c| c.is_ascii_lowercase());
    first_ok && chars.all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

macro_rules! display_as_str {
    ($($name:ident),*) => {$(
        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(self.as_str())
            }
        }
    )*};
}

display_as_str!(Account, Currency, Tag, Link);

impl fmt::Display for Flag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}
