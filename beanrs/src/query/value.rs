//! Values of the query language: scalars, positions and inventories.

use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::fmt;

use rust_decimal::Decimal;

use crate::core::{cost_text, Amount, Cost, Posting};
use crate::syntax::{Currency, Date};

/// Units held in an account, with the lot they belong to and the price
/// written on the posting, if any.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Position {
    /// The units.
    pub units: Amount,
    /// The lot, for units held at cost.
    pub cost: Option<Cost>,
    /// The price written on the posting; never kept in an inventory.
    pub price: Option<Amount>,
}

impl Position {
    /// The position of a posting.
    pub fn of(posting: &Posting) -> Self {
        Self {
            units: posting.units.clone(),
            cost: posting.cost.clone(),
            price: posting.price.clone(),
        }
    }

    /// The total cost: units × cost per unit, or the units when not held at cost.
    pub fn cost_amount(&self) -> Amount {
        match &self.cost {
            Some(c) => Amount::new(self.units.number * c.number, c.currency.clone()),
            None => self.units.clone(),
        }
    }

    /// The amount used to balance a transaction: the cost, else units × price,
    /// else the units.
    pub fn weight(&self) -> Amount {
        match (&self.cost, &self.price) {
            (None, Some(p)) => Amount::new(self.units.number * p.number, p.currency.clone()),
            _ => self.cost_amount(),
        }
    }
}

impl fmt::Display for Position {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.units)?;
        if let Some(c) = &self.cost {
            write!(f, " {}", cost_text(c))?;
        }
        if let Some(p) = &self.price {
            write!(f, " @ {p}")?;
        }
        Ok(())
    }
}

/// A sum of positions: one entry per currency and lot, zeros removed,
/// sorted by currency and then by lot.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Inventory {
    positions: Vec<Position>,
}

impl Inventory {
    /// An empty inventory.
    pub fn new() -> Self {
        Self::default()
    }

    /// The positions, sorted.
    pub fn positions(&self) -> &[Position] {
        &self.positions
    }

    /// Whether nothing is held.
    pub fn is_empty(&self) -> bool {
        self.positions.is_empty()
    }

    /// Adds a position; its price is dropped.
    pub fn add(&mut self, position: &Position) {
        let same = self
            .positions
            .iter_mut()
            .find(|p| p.units.currency == position.units.currency && p.cost == position.cost);
        match same {
            Some(p) => p.units.number += position.units.number,
            None => {
                self.positions.push(Position {
                    units: position.units.clone(),
                    cost: position.cost.clone(),
                    price: None,
                });
                self.positions.sort_by(compare_positions);
            }
        }
        self.positions.retain(|p| !p.units.number.is_zero());
    }

    /// Adds an amount held without cost.
    pub fn add_amount(&mut self, amount: &Amount) {
        self.add(&Position {
            units: amount.clone(),
            cost: None,
            price: None,
        });
    }

    /// Adds every position of another inventory.
    pub fn add_inventory(&mut self, other: &Inventory) {
        for p in &other.positions {
            self.add(p);
        }
    }

    /// Replaces each position by an amount and sums those amounts.
    pub fn map(&self, f: impl Fn(&Position) -> Amount) -> Inventory {
        let mut out = Inventory::new();
        for p in &self.positions {
            out.add_amount(&f(p));
        }
        out
    }

    /// The same inventory with every position negated.
    pub fn neg(&self) -> Inventory {
        let mut out = self.clone();
        for p in &mut out.positions {
            p.units.number = -p.units.number;
        }
        out
    }
}

impl fmt::Display for Inventory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let parts: Vec<String> = self.positions.iter().map(|p| p.to_string()).collect();
        write!(f, "{}", parts.join(", "))
    }
}

/// A value computed by a query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    /// No value. Unlike SQL, `NULL = NULL` is true.
    Null,
    /// `TRUE` or `FALSE`.
    Bool(bool),
    /// A whole number, such as a year or a count.
    Int(i64),
    /// A decimal number.
    Number(Decimal),
    /// Text: accounts, currencies, payees.
    Str(String),
    /// A date.
    Date(Date),
    /// A set of strings, such as tags.
    Set(BTreeSet<String>),
    /// A number with a currency.
    Amount(Amount),
    /// A position of a posting.
    Position(Position),
    /// A sum of positions.
    Inventory(Inventory),
}

impl Value {
    /// Name of the type, for messages.
    pub fn type_name(&self) -> &'static str {
        match self {
            Value::Null => "null",
            Value::Bool(_) => "boolean",
            Value::Int(_) => "integer",
            Value::Number(_) => "number",
            Value::Str(_) => "string",
            Value::Date(_) => "date",
            Value::Set(_) => "set",
            Value::Amount(_) => "amount",
            Value::Position(_) => "position",
            Value::Inventory(_) => "inventory",
        }
    }

    /// Whether the value is a number, an amount, a position or an inventory,
    /// which are shown aligned to the right.
    pub fn is_numeric(&self) -> bool {
        matches!(
            self,
            Value::Int(_)
                | Value::Number(_)
                | Value::Amount(_)
                | Value::Position(_)
                | Value::Inventory(_)
        )
    }

    fn rank(&self) -> u8 {
        match self {
            Value::Null => 0,
            Value::Bool(_) => 1,
            Value::Int(_) | Value::Number(_) => 2,
            Value::Str(_) => 3,
            Value::Date(_) => 4,
            Value::Set(_) => 5,
            Value::Amount(_) => 6,
            Value::Position(_) => 7,
            Value::Inventory(_) => 8,
        }
    }

    fn as_decimal(&self) -> Option<Decimal> {
        match self {
            Value::Int(i) => Some(Decimal::from(*i)),
            Value::Number(n) => Some(*n),
            _ => None,
        }
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Null => Ok(()),
            Value::Bool(true) => write!(f, "TRUE"),
            Value::Bool(false) => write!(f, "FALSE"),
            Value::Int(i) => write!(f, "{i}"),
            Value::Number(n) => write!(f, "{n}"),
            Value::Str(s) => write!(f, "{s}"),
            Value::Date(d) => write!(f, "{d}"),
            Value::Set(s) => {
                let parts: Vec<&str> = s.iter().map(String::as_str).collect();
                write!(f, "{}", parts.join(", "))
            }
            Value::Amount(a) => write!(f, "{a}"),
            Value::Position(p) => write!(f, "{p}"),
            Value::Inventory(i) => write!(f, "{i}"),
        }
    }
}

/// A total order over all values, used for sorting, grouping, `MIN` and `MAX`.
/// Values of different types are ordered by type; integers and numbers
/// compare by value; amounts compare by currency, then number.
pub fn compare(a: &Value, b: &Value) -> Ordering {
    if let (Some(x), Some(y)) = (a.as_decimal(), b.as_decimal()) {
        return x.cmp(&y);
    }
    match (a, b) {
        (Value::Bool(x), Value::Bool(y)) => x.cmp(y),
        (Value::Str(x), Value::Str(y)) => x.cmp(y),
        (Value::Date(x), Value::Date(y)) => x.cmp(y),
        (Value::Set(x), Value::Set(y)) => x.cmp(y),
        (Value::Amount(x), Value::Amount(y)) => compare_amounts(x, y),
        (Value::Position(x), Value::Position(y)) => compare_positions(x, y),
        (Value::Inventory(x), Value::Inventory(y)) => {
            let pairs = x.positions.iter().zip(&y.positions);
            for (p, q) in pairs {
                let o = compare_positions(p, q);
                if o != Ordering::Equal {
                    return o;
                }
            }
            x.positions.len().cmp(&y.positions.len())
        }
        _ => a.rank().cmp(&b.rank()),
    }
}

fn compare_amounts(a: &Amount, b: &Amount) -> Ordering {
    a.currency
        .cmp(&b.currency)
        .then_with(|| a.number.cmp(&b.number))
}

fn compare_positions(a: &Position, b: &Position) -> Ordering {
    a.units
        .currency
        .cmp(&b.units.currency)
        .then_with(|| compare_costs(&a.cost, &b.cost))
        .then_with(|| a.units.number.cmp(&b.units.number))
}

fn compare_costs(a: &Option<Cost>, b: &Option<Cost>) -> Ordering {
    match (a, b) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Less,
        (Some(_), None) => Ordering::Greater,
        (Some(x), Some(y)) => x
            .currency
            .cmp(&y.currency)
            .then_with(|| x.number.cmp(&y.number))
            .then_with(|| x.date.cmp(&y.date))
            .then_with(|| x.label.cmp(&y.label)),
    }
}

/// Latest price of each commodity in each currency.
#[derive(Debug, Clone, Default)]
pub(crate) struct Prices(pub std::collections::BTreeMap<(Currency, Currency), Decimal>);

impl Prices {
    /// Market value of a position: units at the latest price in the cost
    /// currency, else at the price written on the posting, else at cost.
    /// Units not held at cost are their own value.
    pub fn value(&self, p: &Position) -> Amount {
        let Some(cost) = &p.cost else {
            return p.units.clone();
        };
        let key = (p.units.currency.clone(), cost.currency.clone());
        let rate = match (self.0.get(&key), &p.price) {
            (Some(r), _) => *r,
            (None, Some(price)) if price.currency == cost.currency => price.number,
            _ => cost.number,
        };
        Amount::new(p.units.number * rate, cost.currency.clone())
    }
}
