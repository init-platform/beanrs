//! Computing compiled expressions on one row: an entry, and a posting of it
//! when the row comes from a transaction.

use std::cmp::Ordering;
use std::collections::BTreeSet;

use regex::Regex;
use rust_decimal::Decimal;

use super::ast::BinOp;
use super::compile::{Col, Ex, Fun};
use super::value::{compare, Inventory, Position, Prices, Value};
use super::QueryError;
use crate::core::{print_directive, Amount, Directive, Kind, Meta, MetaValue, Posting};
use crate::syntax::{Account, Date};

/// What every row shares: file names and prices.
pub(crate) struct Env<'a> {
    pub files: &'a [String],
    pub prices: Prices,
}

/// One row: an entry, possibly one of its postings, and the running balance.
pub(crate) struct Row<'a> {
    pub entry: &'a Directive,
    pub posting: Option<&'a Posting>,
    pub balance: Option<&'a Inventory>,
    pub env: &'a Env<'a>,
}

type Result<T> = std::result::Result<T, QueryError>;

/// Evaluates `ex`. `row` is `None` after grouping, where only constants and
/// aggregate results (`aggs`) are available.
pub(crate) fn eval(ex: &Ex, row: Option<&Row>, aggs: &[Value]) -> Result<Value> {
    match ex {
        Ex::Lit(v) => Ok(v.clone()),
        Ex::Agg(i) => Ok(aggs.get(*i).cloned().unwrap_or(Value::Null)),
        Ex::Col(c) => match row {
            Some(r) => Ok(column(*c, r)),
            None => Err(QueryError::new("a column is used outside an aggregate")),
        },
        Ex::Fun(f, args) => {
            let values = args
                .iter()
                .map(|a| eval(a, row, aggs))
                .collect::<Result<Vec<_>>>()?;
            function(*f, &values, row)
        }
        Ex::Not(e) => Ok(Value::Bool(!truthy(&eval(e, row, aggs)?)?)),
        Ex::Search(e, re) => search(&eval(e, row, aggs)?, re),
        Ex::Tuple(items) => {
            let set = items
                .iter()
                .map(|i| eval(i, row, aggs))
                .collect::<Result<Vec<_>>>()?;
            Ok(Value::Set(set.iter().map(|v| v.to_string()).collect()))
        }
        Ex::Bin(op, l, r) => binary(*op, l, r, row, aggs),
    }
}

/// Whether a filter value lets the row through. `NULL` does not.
pub(crate) fn truthy(v: &Value) -> Result<bool> {
    match v {
        Value::Bool(b) => Ok(*b),
        Value::Null => Ok(false),
        other => Err(QueryError::new(format!(
            "expected a boolean, found {}",
            other.type_name()
        ))),
    }
}

fn binary(op: BinOp, l: &Ex, r: &Ex, row: Option<&Row>, aggs: &[Value]) -> Result<Value> {
    let left = eval(l, row, aggs)?;
    match op {
        BinOp::And if !truthy(&left)? => return Ok(Value::Bool(false)),
        BinOp::Or if truthy(&left)? => return Ok(Value::Bool(true)),
        _ => {}
    }
    let right = eval(r, row, aggs)?;
    let b = match op {
        BinOp::And | BinOp::Or => truthy(&right)?,
        BinOp::Eq => equal(&left, &right),
        BinOp::Ne => !equal(&left, &right),
        BinOp::Lt => order(&left, &right)? == Some(Ordering::Less),
        BinOp::Le => matches!(
            order(&left, &right)?,
            Some(Ordering::Less | Ordering::Equal)
        ),
        BinOp::Gt => order(&left, &right)? == Some(Ordering::Greater),
        BinOp::Ge => matches!(
            order(&left, &right)?,
            Some(Ordering::Greater | Ordering::Equal)
        ),
        BinOp::Match => match &right {
            Value::Str(p) => {
                let re = Regex::new(p).map_err(|err| {
                    QueryError::new(format!("invalid regular expression `{p}`: {err}"))
                })?;
                return search(&left, &re);
            }
            Value::Null => false,
            other => {
                return Err(QueryError::new(format!(
                    "the pattern of `~` must be a string, found {}",
                    other.type_name()
                )))
            }
        },
        BinOp::In => contains(&right, &left)?,
    };
    Ok(Value::Bool(b))
}

/// A string compared with a date is read as a date.
fn coerce(a: &Value, b: &Value) -> (Value, Value) {
    let as_date = |s: &str| Date::parse_from_str(s, "%Y-%m-%d").ok().map(Value::Date);
    match (a, b) {
        (Value::Date(_), Value::Str(s)) => (a.clone(), as_date(s).unwrap_or_else(|| b.clone())),
        (Value::Str(s), Value::Date(_)) => (as_date(s).unwrap_or_else(|| a.clone()), b.clone()),
        _ => (a.clone(), b.clone()),
    }
}

fn equal(a: &Value, b: &Value) -> bool {
    let (a, b) = coerce(a, b);
    compare(&a, &b) == Ordering::Equal && (a.type_name() == b.type_name() || numeric_pair(&a, &b))
}

fn numeric_pair(a: &Value, b: &Value) -> bool {
    matches!(
        (a, b),
        (Value::Int(_), Value::Number(_)) | (Value::Number(_), Value::Int(_))
    )
}

/// Ordering for `<` and friends: `None` when either side is `NULL`;
/// an error for values of different types.
fn order(a: &Value, b: &Value) -> Result<Option<Ordering>> {
    let (a, b) = coerce(a, b);
    if a == Value::Null || b == Value::Null {
        return Ok(None);
    }
    if a.type_name() != b.type_name() && !numeric_pair(&a, &b) {
        return Err(QueryError::new(format!(
            "cannot compare {} with {}",
            a.type_name(),
            b.type_name()
        )));
    }
    Ok(Some(compare(&a, &b)))
}

/// `~`: a search anywhere in the string; on a set, in any element.
fn search(v: &Value, re: &Regex) -> Result<Value> {
    let found = match v {
        Value::Null => false,
        Value::Str(s) => re.is_match(s),
        Value::Set(items) => items.iter().any(|s| re.is_match(s)),
        other => {
            return Err(QueryError::new(format!(
                "`~` needs a string, found {}",
                other.type_name()
            )))
        }
    };
    Ok(Value::Bool(found))
}

/// `IN`: membership in a set or a list.
fn contains(container: &Value, item: &Value) -> Result<bool> {
    match container {
        Value::Null => Ok(false),
        Value::Set(items) => Ok(match item {
            Value::Null => false,
            v => items.contains(&v.to_string()),
        }),
        other => Err(QueryError::new(format!(
            "the right side of IN must be a set or a list, found {}",
            other.type_name()
        ))),
    }
}

fn opt_str(s: Option<&str>) -> Value {
    s.map_or(Value::Null, |s| Value::Str(s.to_owned()))
}

fn set<'a>(items: impl Iterator<Item = &'a str>) -> Value {
    Value::Set(items.map(str::to_owned).collect())
}

/// The name of a directive type, as the `type` column shows it.
pub(crate) fn type_name(kind: &Kind) -> &'static str {
    match kind {
        Kind::Open { .. } => "open",
        Kind::Close { .. } => "close",
        Kind::Commodity { .. } => "commodity",
        Kind::Balance { .. } => "balance",
        Kind::Pad { .. } => "pad",
        Kind::Note { .. } => "note",
        Kind::Document { .. } => "document",
        Kind::Price { .. } => "price",
        Kind::Event { .. } => "event",
        Kind::Query { .. } => "query",
        Kind::Custom { .. } => "custom",
        Kind::Transaction(_) => "transaction",
    }
}

/// The single account a directive is about, if any.
pub(crate) fn entry_account(kind: &Kind) -> Option<&Account> {
    match kind {
        Kind::Open { account, .. }
        | Kind::Close { account }
        | Kind::Balance { account, .. }
        | Kind::Pad { account, .. }
        | Kind::Note { account, .. }
        | Kind::Document { account, .. } => Some(account),
        _ => None,
    }
}

/// A stable identifier computed from the printed text of the entry: the
/// 128-bit FNV-1a hash, in hexadecimal.
pub(crate) fn entry_id(entry: &Directive) -> String {
    let mut hash: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
    for byte in print_directive(entry).bytes() {
        hash ^= u128::from(byte);
        hash = hash.wrapping_mul(0x0000_0000_0100_0000_0000_0000_0000_013b);
    }
    format!("{hash:032x}")
}

fn column(col: Col, row: &Row) -> Value {
    match row.posting {
        Some(p) => posting_column(col, p, row).unwrap_or_else(|| entry_column(col, row)),
        None => entry_column(col, row),
    }
}

fn entry_column(col: Col, row: &Row) -> Value {
    let entry = row.entry;
    let txn = match &entry.kind {
        Kind::Transaction(t) => Some(t),
        _ => None,
    };
    match col {
        Col::Type => Value::Str(type_name(&entry.kind).to_owned()),
        Col::Id => Value::Str(entry_id(entry)),
        Col::Date => Value::Date(entry.date),
        Col::Year => Value::Int(i64::from(chrono::Datelike::year(&entry.date))),
        Col::Month => Value::Int(i64::from(chrono::Datelike::month(&entry.date))),
        Col::Day => Value::Int(i64::from(chrono::Datelike::day(&entry.date))),
        Col::Flag => txn.map_or(Value::Null, |t| Value::Str(t.flag.to_string())),
        Col::Payee => opt_str(txn.and_then(|t| t.payee.as_deref())),
        Col::Narration => opt_str(txn.and_then(|t| t.narration.as_deref())),
        Col::Description => description(
            txn.and_then(|t| t.payee.as_deref()),
            txn.and_then(|t| t.narration.as_deref()),
        ),
        Col::Tags => match &entry.kind {
            Kind::Transaction(t) => set(t.tags.iter().map(|t| t.as_str())),
            Kind::Document { tags, .. } => set(tags.iter().map(|t| t.as_str())),
            _ => Value::Set(BTreeSet::new()),
        },
        Col::Links => match &entry.kind {
            Kind::Transaction(t) => set(t.links.iter().map(|l| l.as_str())),
            Kind::Document { links, .. } => set(links.iter().map(|l| l.as_str())),
            _ => Value::Set(BTreeSet::new()),
        },
        Col::Filename => opt_str(row.env.files.get(entry.location.file.0).map(String::as_str)),
        Col::Account => match &entry.kind {
            Kind::Transaction(t) => set(t.postings.iter().map(|p| p.account.as_str())),
            kind => opt_str(entry_account(kind).map(Account::as_str)),
        },
        _ => Value::Null,
    }
}

fn description(payee: Option<&str>, narration: Option<&str>) -> Value {
    match (payee, narration) {
        (Some(p), Some(n)) => Value::Str(format!("{p} | {n}")),
        (p, n) => opt_str(p.or(n)),
    }
}

fn posting_column(col: Col, p: &Posting, row: &Row) -> Option<Value> {
    let cost = p.cost.as_ref();
    Some(match col {
        Col::Account => Value::Str(p.account.as_str().to_owned()),
        Col::Position => Value::Position(Position::of(p)),
        Col::Number => Value::Number(p.units.number),
        Col::Currency => Value::Str(p.units.currency.as_str().to_owned()),
        Col::CostNumber => cost.map_or(Value::Null, |c| Value::Number(c.number)),
        Col::CostCurrency => cost.map_or(Value::Null, |c| Value::Str(c.currency.to_string())),
        Col::CostDate => cost.map_or(Value::Null, |c| Value::Date(c.date)),
        Col::CostLabel => opt_str(cost.and_then(|c| c.label.as_deref())),
        Col::Price => p.price.clone().map_or(Value::Null, Value::Amount),
        Col::Weight => Value::Amount(p.weight()),
        Col::Balance => row.balance.cloned().map_or(Value::Null, Value::Inventory),
        Col::PostingFlag => p.flag.map_or(Value::Null, |f| Value::Str(f.to_string())),
        Col::OtherAccounts => match &row.entry.kind {
            Kind::Transaction(t) => set(t
                .postings
                .iter()
                .filter(|q| !std::ptr::eq(*q, p))
                .map(|q| q.account.as_str())),
            _ => Value::Null,
        },
        _ => return None,
    })
}

fn function(f: Fun, args: &[Value], row: Option<&Row>) -> Result<Value> {
    let arg = &args[0];
    match f {
        Fun::Units | Fun::Cost | Fun::Weight | Fun::Value => convert(f, arg, row),
        Fun::Day | Fun::Month | Fun::Year => date_part(f, arg),
        Fun::Length => match arg {
            Value::Null => Ok(Value::Null),
            Value::Str(s) => Ok(Value::Int(s.chars().count() as i64)),
            Value::Set(s) => Ok(Value::Int(s.len() as i64)),
            Value::Inventory(i) => Ok(Value::Int(i.positions().len() as i64)),
            other => Err(type_error("LENGTH", other)),
        },
        Fun::Parent | Fun::Leaf | Fun::Root => account_part(f, args),
        Fun::Number | Fun::Currency => amount_part(f, arg),
        Fun::Str => Ok(match arg {
            Value::Null => Value::Null,
            v => Value::Str(v.to_string()),
        }),
        Fun::Meta | Fun::EntryMeta | Fun::AnyMeta => meta(f, arg, row),
        Fun::HasAccount => has_account(arg, row),
    }
}

fn type_error(name: &str, v: &Value) -> QueryError {
    QueryError::new(format!("{name} cannot take a {}", v.type_name()))
}

fn convert(f: Fun, v: &Value, row: Option<&Row>) -> Result<Value> {
    let name = match f {
        Fun::Units => "UNITS",
        Fun::Cost => "COST",
        Fun::Weight => "WEIGHT",
        _ => "VALUE",
    };
    let prices = row.map(|r| &r.env.prices);
    let empty = Prices::default();
    let prices = prices.unwrap_or(&empty);
    let one = |p: &Position| -> Amount {
        match f {
            Fun::Units => p.units.clone(),
            Fun::Cost => p.cost_amount(),
            Fun::Weight => p.weight(),
            _ => prices.value(p),
        }
    };
    match v {
        Value::Null => Ok(Value::Null),
        Value::Amount(a) => Ok(Value::Amount(a.clone())),
        Value::Position(p) => Ok(Value::Amount(one(p))),
        Value::Inventory(i) => Ok(Value::Inventory(i.map(one))),
        other => Err(type_error(name, other)),
    }
}

fn date_part(f: Fun, v: &Value) -> Result<Value> {
    use chrono::Datelike;
    let Value::Date(d) = v else {
        return match v {
            Value::Null => Ok(Value::Null),
            other => Err(type_error("a date function", other)),
        };
    };
    let n = match f {
        Fun::Day => d.day() as i64,
        Fun::Month => d.month() as i64,
        _ => i64::from(d.year()),
    };
    Ok(Value::Int(n))
}

fn account_part(f: Fun, args: &[Value]) -> Result<Value> {
    let name = match &args[0] {
        Value::Null => return Ok(Value::Null),
        Value::Str(s) => s.as_str(),
        other => return Err(type_error("an account function", other)),
    };
    let parts: Vec<&str> = name.split(':').collect();
    Ok(match f {
        Fun::Parent if parts.len() > 1 => Value::Str(parts[..parts.len() - 1].join(":")),
        Fun::Parent => Value::Null,
        Fun::Leaf => Value::Str(parts[parts.len() - 1].to_owned()),
        _ => {
            let n = match &args[1] {
                Value::Int(n) if *n > 0 => *n as usize,
                other => return Err(type_error("ROOT as a count", other)),
            };
            Value::Str(parts[..n.min(parts.len())].join(":"))
        }
    })
}

fn amount_part(f: Fun, v: &Value) -> Result<Value> {
    let amount = match v {
        Value::Null => return Ok(Value::Null),
        Value::Amount(a) => a.clone(),
        Value::Position(p) => p.units.clone(),
        other => return Err(type_error("NUMBER or CURRENCY", other)),
    };
    Ok(match f {
        Fun::Number => Value::Number(amount.number),
        _ => Value::Str(amount.currency.to_string()),
    })
}

fn meta_value(v: &MetaValue) -> Value {
    match v {
        MetaValue::Empty => Value::Null,
        MetaValue::String(s) => Value::Str(s.clone()),
        MetaValue::Account(a) => Value::Str(a.to_string()),
        MetaValue::Currency(c) => Value::Str(c.to_string()),
        MetaValue::Date(d) => Value::Date(*d),
        MetaValue::Tag(t) => Value::Str(t.to_string()),
        MetaValue::Link(l) => Value::Str(l.to_string()),
        MetaValue::Bool(b) => Value::Bool(*b),
        MetaValue::Number(n) => Value::Number(*n),
        MetaValue::Amount(a) => Value::Amount(a.clone()),
    }
}

fn meta(f: Fun, key: &Value, row: Option<&Row>) -> Result<Value> {
    let Value::Str(key) = key else {
        return Err(type_error("a META function as a key", key));
    };
    let Some(row) = row else {
        return Ok(Value::Null);
    };
    let lookup = |m: &Meta| m.get(key).map(meta_value);
    let posting = row.posting.and_then(|p| lookup(&p.meta));
    let entry = lookup(&row.entry.meta);
    Ok(match f {
        Fun::Meta => posting,
        Fun::EntryMeta => entry,
        _ => posting.or(entry),
    }
    .unwrap_or(Value::Null))
}

fn has_account(pattern: &Value, row: Option<&Row>) -> Result<Value> {
    let Value::Str(p) = pattern else {
        return Err(type_error("HAS_ACCOUNT", pattern));
    };
    let re = Regex::new(p)
        .map_err(|err| QueryError::new(format!("invalid regular expression `{p}`: {err}")))?;
    let Some(row) = row else {
        return Ok(Value::Bool(false));
    };
    let found = match &row.entry.kind {
        Kind::Transaction(t) => t.postings.iter().any(|q| re.is_match(q.account.as_str())),
        kind => entry_account(kind).is_some_and(|a| re.is_match(a.as_str())),
    };
    Ok(Value::Bool(found))
}

/// Adds `v` to a running sum. Numbers stay numbers; amounts, positions and
/// inventories sum into an inventory.
pub(crate) fn add(sum: Value, v: &Value) -> Result<Value> {
    let inv = |mut i: Inventory, v: &Value| -> Option<Inventory> {
        match v {
            Value::Amount(a) => i.add_amount(a),
            Value::Position(p) => i.add(p),
            Value::Inventory(o) => i.add_inventory(o),
            _ => return None,
        }
        Some(i)
    };
    Ok(match (sum, v) {
        (s, Value::Null) => s,
        (Value::Null, Value::Int(n)) => Value::Int(*n),
        (Value::Null, Value::Number(n)) => Value::Number(*n),
        (Value::Null, other) => match inv(Inventory::new(), other) {
            Some(i) => Value::Inventory(i),
            None => return Err(type_error("SUM", other)),
        },
        (Value::Int(a), Value::Int(b)) => Value::Int(a + b),
        (Value::Int(a), Value::Number(b)) => Value::Number(Decimal::from(a) + b),
        (Value::Number(a), Value::Int(b)) => Value::Number(a + Decimal::from(*b)),
        (Value::Number(a), Value::Number(b)) => Value::Number(a + b),
        (Value::Inventory(i), other) => match inv(i, other) {
            Some(i) => Value::Inventory(i),
            None => return Err(type_error("SUM", other)),
        },
        (_, other) => return Err(type_error("SUM", other)),
    })
}
