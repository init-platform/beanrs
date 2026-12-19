//! Running a plan over entries: filtering, grouping, ordering.

use std::cmp::Ordering;

use super::compile::{AggFun, Aggregate, Ex, Plan};
use super::eval::{add, eval, truthy, Env, Row};
use super::value::{compare, Inventory, Position, Value};
use super::{QueryError, Table};
use crate::core::{Directive, Kind};

type Result<T> = std::result::Result<T, QueryError>;

/// Keeps the entries that pass the `FROM` filter.
pub(crate) fn filter_entries<'a>(
    entries: &'a [Directive],
    filter: &Option<Ex>,
    env: &Env,
) -> Result<Vec<&'a Directive>> {
    let mut out = Vec::new();
    for entry in entries {
        let keep = match filter {
            Some(f) => {
                let row = Row {
                    entry,
                    posting: None,
                    balance: None,
                    env,
                };
                truthy(&eval(f, Some(&row), &[])?)?
            }
            None => true,
        };
        if keep {
            out.push(entry);
        }
    }
    Ok(out)
}

/// The state of one aggregate within one group.
#[derive(Debug, Clone)]
enum Acc {
    Count(i64),
    Value(Option<Value>),
    Sum(Value),
}

impl Acc {
    fn new(fun: AggFun) -> Self {
        match fun {
            AggFun::Count => Acc::Count(0),
            AggFun::Sum => Acc::Sum(Value::Null),
            _ => Acc::Value(None),
        }
    }

    fn feed(&mut self, fun: AggFun, v: Option<Value>) -> Result<()> {
        match self {
            Acc::Count(n) => *n += 1,
            Acc::Sum(s) => {
                let current = std::mem::replace(s, Value::Null);
                *s = add(current, &v.unwrap_or(Value::Null))?;
            }
            Acc::Value(slot) => {
                let v = v.unwrap_or(Value::Null);
                let replace = match (fun, slot.as_ref()) {
                    (_, None) => true,
                    (AggFun::Last, _) => true,
                    (AggFun::Min, Some(old)) => {
                        v != Value::Null
                            && (old == &Value::Null || compare(&v, old) == Ordering::Less)
                    }
                    (AggFun::Max, Some(old)) => compare(&v, old) == Ordering::Greater,
                    _ => false,
                };
                if replace {
                    *slot = Some(v);
                }
            }
        }
        Ok(())
    }

    fn finish(self) -> Value {
        match self {
            Acc::Count(n) => Value::Int(n),
            Acc::Value(v) => v.unwrap_or(Value::Null),
            Acc::Sum(s) => s,
        }
    }
}

struct Group {
    key: Vec<Value>,
    accs: Vec<Acc>,
}

/// Runs a plan over the entries that passed the `FROM` filter.
pub(crate) fn run(plan: &Plan, entries: &[&Directive], env: &Env) -> Result<Table> {
    let mut rows: Vec<Vec<Value>> = Vec::new();
    let mut groups: Vec<Group> = Vec::new();
    if plan.aggregated() && plan.group.is_empty() {
        groups.push(new_group(Vec::new(), &plan.aggregates));
    }
    let mut balance = Inventory::new();
    for entry in entries {
        let Kind::Transaction(txn) = &entry.kind else {
            continue;
        };
        for posting in &txn.postings {
            let mut row = Row {
                entry,
                posting: Some(posting),
                balance: None,
                env,
            };
            if let Some(f) = &plan.filter {
                if !truthy(&eval(f, Some(&row), &[])?)? {
                    continue;
                }
            }
            let snapshot;
            if plan.needs_balance() {
                balance.add(&Position::of(posting));
                snapshot = balance.clone();
                row.balance = Some(&snapshot);
            }
            if plan.aggregated() {
                feed_group(plan, &row, &mut groups)?;
            } else {
                let values = plan
                    .targets
                    .iter()
                    .map(|t| eval(t, Some(&row), &[]))
                    .collect::<Result<Vec<_>>>()?;
                rows.push(values);
            }
        }
    }
    if plan.aggregated() {
        rows = finish_groups(plan, groups)?;
    }
    Ok(finish(plan, rows))
}

fn new_group(key: Vec<Value>, aggregates: &[Aggregate]) -> Group {
    Group {
        key,
        accs: aggregates.iter().map(|a| Acc::new(a.fun)).collect(),
    }
}

fn feed_group(plan: &Plan, row: &Row, groups: &mut Vec<Group>) -> Result<()> {
    let key = plan
        .group
        .iter()
        .map(|i| eval(&plan.targets[*i], Some(row), &[]))
        .collect::<Result<Vec<_>>>()?;
    let index = match groups.iter().position(|g| same_key(&g.key, &key)) {
        Some(i) => i,
        None => {
            groups.push(new_group(key, &plan.aggregates));
            groups.len() - 1
        }
    };
    let group = &mut groups[index];
    for (acc, agg) in group.accs.iter_mut().zip(&plan.aggregates) {
        let v = match &agg.arg {
            Some(a) => Some(eval(a, Some(row), &[])?),
            None => None,
        };
        acc.feed(agg.fun, v)?;
    }
    Ok(())
}

fn same_key(a: &[Value], b: &[Value]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(x, y)| compare(x, y) == Ordering::Equal)
}

fn finish_groups(plan: &Plan, groups: Vec<Group>) -> Result<Vec<Vec<Value>>> {
    let mut rows = Vec::new();
    for g in groups {
        let aggs: Vec<Value> = g.accs.into_iter().map(Acc::finish).collect();
        let mut row = Vec::new();
        for (i, target) in plan.targets.iter().enumerate() {
            let v = match plan.group.iter().position(|k| *k == i) {
                Some(k) => g.key[k].clone(),
                None => eval(target, None, &aggs)?,
            };
            row.push(v);
        }
        rows.push(row);
    }
    Ok(rows)
}

fn finish(plan: &Plan, mut rows: Vec<Vec<Value>>) -> Table {
    if plan.distinct {
        let mut unique: Vec<Vec<Value>> = Vec::new();
        for row in rows {
            let seen = unique
                .iter()
                .any(|u| same_key(&u[..plan.visible], &row[..plan.visible]));
            if !seen {
                unique.push(row);
            }
        }
        rows = unique;
    }
    if !plan.order.is_empty() {
        rows.sort_by(|a, b| {
            for (i, desc) in &plan.order {
                let o = compare(&a[*i], &b[*i]);
                let o = if *desc { o.reverse() } else { o };
                if o != Ordering::Equal {
                    return o;
                }
            }
            Ordering::Equal
        });
    }
    if let Some(n) = plan.limit {
        rows.truncate(n);
    }
    for row in &mut rows {
        row.truncate(plan.visible);
    }
    Table {
        columns: plan.names[..plan.visible].to_vec(),
        rows,
    }
}
