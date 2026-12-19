//! Turning a `SELECT` statement into a plan: names resolved to columns and
//! functions, aggregates numbered, grouping and ordering keys found.

use regex::Regex;

use super::ast::{render_expr, BinOp, Expr, From, Select, Target};
use super::value::Value;
use super::QueryError;
use crate::syntax::Date;

/// A column of the joined table of postings and their entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Col {
    Type,
    Id,
    Date,
    Year,
    Month,
    Day,
    Flag,
    Payee,
    Narration,
    Description,
    Tags,
    Links,
    Filename,
    Account,
    Position,
    Number,
    Currency,
    CostNumber,
    CostCurrency,
    CostDate,
    CostLabel,
    Price,
    Weight,
    Balance,
    PostingFlag,
    OtherAccounts,
}

/// Columns: name, column, whether it exists on whole entries (`FROM`).
pub(crate) const COLUMNS: [(&str, Col, bool); 26] = [
    ("type", Col::Type, true),
    ("id", Col::Id, true),
    ("date", Col::Date, true),
    ("year", Col::Year, true),
    ("month", Col::Month, true),
    ("day", Col::Day, true),
    ("flag", Col::Flag, true),
    ("payee", Col::Payee, true),
    ("narration", Col::Narration, true),
    ("description", Col::Description, true),
    ("tags", Col::Tags, true),
    ("links", Col::Links, true),
    ("filename", Col::Filename, true),
    ("account", Col::Account, true),
    ("position", Col::Position, false),
    ("number", Col::Number, false),
    ("currency", Col::Currency, false),
    ("cost_number", Col::CostNumber, false),
    ("cost_currency", Col::CostCurrency, false),
    ("cost_date", Col::CostDate, false),
    ("cost_label", Col::CostLabel, false),
    ("price", Col::Price, false),
    ("weight", Col::Weight, false),
    ("balance", Col::Balance, false),
    ("posting_flag", Col::PostingFlag, false),
    ("other_accounts", Col::OtherAccounts, false),
];

/// Columns selected by `SELECT *`.
pub(crate) const DEFAULT_COLUMNS: [&str; 6] =
    ["date", "flag", "payee", "narration", "account", "position"];

/// A function of one row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fun {
    Units,
    Cost,
    Weight,
    Value,
    Day,
    Month,
    Year,
    Length,
    Parent,
    Leaf,
    Root,
    Number,
    Currency,
    Str,
    Meta,
    EntryMeta,
    AnyMeta,
    HasAccount,
}

/// Functions: name, function, number of arguments.
pub(crate) const FUNCTIONS: [(&str, Fun, usize); 18] = [
    ("units", Fun::Units, 1),
    ("cost", Fun::Cost, 1),
    ("weight", Fun::Weight, 1),
    ("value", Fun::Value, 1),
    ("day", Fun::Day, 1),
    ("month", Fun::Month, 1),
    ("year", Fun::Year, 1),
    ("length", Fun::Length, 1),
    ("parent", Fun::Parent, 1),
    ("leaf", Fun::Leaf, 1),
    ("root", Fun::Root, 2),
    ("number", Fun::Number, 1),
    ("currency", Fun::Currency, 1),
    ("str", Fun::Str, 1),
    ("meta", Fun::Meta, 1),
    ("entry_meta", Fun::EntryMeta, 1),
    ("any_meta", Fun::AnyMeta, 1),
    ("has_account", Fun::HasAccount, 1),
];

/// A function over the rows of a group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AggFun {
    Count,
    First,
    Last,
    Min,
    Max,
    Sum,
}

const AGGREGATES: [(&str, AggFun); 6] = [
    ("count", AggFun::Count),
    ("first", AggFun::First),
    ("last", AggFun::Last),
    ("min", AggFun::Min),
    ("max", AggFun::Max),
    ("sum", AggFun::Sum),
];

/// A compiled expression.
#[derive(Debug, Clone)]
pub(crate) enum Ex {
    Lit(Value),
    Col(Col),
    Fun(Fun, Vec<Ex>),
    /// The result of aggregate number `n` of the plan.
    Agg(usize),
    Not(Box<Ex>),
    Bin(BinOp, Box<Ex>, Box<Ex>),
    /// `~` with a constant pattern, compiled once.
    Search(Box<Ex>, Regex),
    Tuple(Vec<Ex>),
}

/// One aggregate: its function and argument (`None` for `*`).
#[derive(Debug, Clone)]
pub(crate) struct Aggregate {
    pub fun: AggFun,
    pub arg: Option<Ex>,
}

/// The period operators of `FROM`.
#[derive(Debug, Clone, Default)]
pub(crate) struct Period {
    pub open: Option<Date>,
    pub close: Option<Option<Date>>,
    pub clear: bool,
}

/// A compiled `SELECT`.
#[derive(Debug, Clone)]
pub(crate) struct Plan {
    pub period: Period,
    pub from: Option<Ex>,
    pub filter: Option<Ex>,
    /// Targets; those after `visible` exist only for grouping or ordering.
    pub targets: Vec<Ex>,
    pub names: Vec<String>,
    pub visible: usize,
    pub aggregates: Vec<Aggregate>,
    /// Indexes of the targets that form the group key.
    pub group: Vec<usize>,
    /// Target index and `DESC`.
    pub order: Vec<(usize, bool)>,
    pub distinct: bool,
    pub limit: Option<usize>,
    pub uses_balance: bool,
}

/// Compiles the `FROM` clause alone, for `PRINT`.
pub(crate) fn compile_from(from: &Option<From>) -> Result<(Period, Option<Ex>), QueryError> {
    let Some(f) = from else {
        return Ok((Period::default(), None));
    };
    let period = Period {
        open: f.open,
        close: f.close,
        clear: f.clear,
    };
    let filter = match &f.filter {
        Some(e) => Some(Compiler::new(Scope::Entry).expr(e)?),
        None => None,
    };
    Ok((period, filter))
}

/// Compiles a `SELECT` statement.
pub(crate) fn compile(select: &Select) -> Result<Plan, QueryError> {
    let mut targets: Vec<Target> = match &select.targets {
        Some(t) => t.clone(),
        None => DEFAULT_COLUMNS
            .iter()
            .map(|n| Target {
                expr: Expr::Name((*n).to_owned()),
                alias: None,
            })
            .collect(),
    };
    let visible = targets.len();
    let group = resolve_keys(&mut targets, &select.group_by, "GROUP BY")?;
    let order_exprs: Vec<Expr> = select.order_by.iter().map(|(e, _)| e.clone()).collect();
    let order_idx = resolve_keys(&mut targets, &order_exprs, "ORDER BY")?;
    let order = order_idx
        .into_iter()
        .zip(select.order_by.iter().map(|(_, d)| *d))
        .collect();

    let mut c = Compiler::new(Scope::Posting);
    c.allow_aggregates = true;
    let compiled: Vec<Ex> = targets
        .iter()
        .map(|t| c.expr(&t.expr))
        .collect::<Result<_, _>>()?;
    let aggregates = c.aggregates;
    let (period, from) = compile_from(&select.from)?;
    let filter = match &select.filter {
        Some(e) => Some(Compiler::new(Scope::Posting).expr(e)?),
        None => None,
    };
    let group = check_grouping(&targets, &compiled, group, !aggregates.is_empty(), visible)?;
    let uses_balance = compiled.iter().any(uses_balance);
    Ok(Plan {
        period,
        from,
        filter,
        names: targets.iter().map(target_name).collect(),
        targets: compiled,
        visible,
        aggregates,
        group,
        order,
        distinct: select.distinct,
        limit: select.limit,
        uses_balance,
    })
}

fn target_name(t: &Target) -> String {
    t.alias.clone().unwrap_or_else(|| render_expr(&t.expr))
}

/// Finds the target each key refers to: a 1-based position, a target name
/// or an expression equal to a target. Other expressions become hidden targets.
fn resolve_keys(
    targets: &mut Vec<Target>,
    keys: &[Expr],
    clause: &str,
) -> Result<Vec<usize>, QueryError> {
    let mut out = Vec::new();
    for key in keys {
        let index = match key {
            Expr::Literal(Value::Int(n)) => {
                let n = *n as usize;
                if n == 0 || n > targets.len() {
                    return Err(QueryError::new(format!(
                        "{clause} {n} does not name a target"
                    )));
                }
                n - 1
            }
            Expr::Name(name) => targets
                .iter()
                .position(|t| t.alias.as_deref() == Some(name.as_str()) || &t.expr == key)
                .unwrap_or_else(|| push_hidden(targets, key)),
            _ => targets
                .iter()
                .position(|t| &t.expr == key)
                .unwrap_or_else(|| push_hidden(targets, key)),
        };
        out.push(index);
    }
    Ok(out)
}

fn push_hidden(targets: &mut Vec<Target>, expr: &Expr) -> usize {
    targets.push(Target {
        expr: expr.clone(),
        alias: None,
    });
    targets.len() - 1
}

/// In an aggregated query every target without an aggregate must be a group
/// key. Without `GROUP BY` those targets form the key.
fn check_grouping(
    targets: &[Target],
    compiled: &[Ex],
    group: Vec<usize>,
    aggregated: bool,
    visible: usize,
) -> Result<Vec<usize>, QueryError> {
    if !aggregated {
        if !group.is_empty() {
            return Err(QueryError::new(
                "GROUP BY needs an aggregate function among the targets",
            ));
        }
        return Ok(group);
    }
    let mut group = group;
    if group.is_empty() {
        group = (0..visible)
            .filter(|i| !has_aggregate(&compiled[*i]))
            .collect();
    }
    for (i, ex) in compiled.iter().enumerate() {
        if group.contains(&i) {
            if has_aggregate(ex) {
                return Err(QueryError::new(format!(
                    "cannot group by an aggregate: {}",
                    target_name(&targets[i])
                )));
            }
            continue;
        }
        if has_bare_column(ex) {
            return Err(QueryError::new(format!(
                "`{}` must be in GROUP BY or inside an aggregate function",
                target_name(&targets[i])
            )));
        }
    }
    Ok(group)
}

fn children(ex: &Ex) -> Vec<&Ex> {
    match ex {
        Ex::Lit(_) | Ex::Col(_) | Ex::Agg(_) => Vec::new(),
        Ex::Fun(_, args) | Ex::Tuple(args) => args.iter().collect(),
        Ex::Not(e) | Ex::Search(e, _) => vec![e],
        Ex::Bin(_, l, r) => vec![l, r],
    }
}

fn has_aggregate(ex: &Ex) -> bool {
    matches!(ex, Ex::Agg(_)) || children(ex).into_iter().any(has_aggregate)
}

fn has_bare_column(ex: &Ex) -> bool {
    matches!(ex, Ex::Col(_)) || children(ex).into_iter().any(has_bare_column)
}

fn uses_balance(ex: &Ex) -> bool {
    matches!(ex, Ex::Col(Col::Balance)) || children(ex).into_iter().any(uses_balance)
}

/// Aggregates found inside the arguments of aggregates also count.
fn agg_uses_balance(a: &Aggregate) -> bool {
    a.arg.as_ref().is_some_and(uses_balance)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scope {
    Entry,
    Posting,
}

struct Compiler {
    scope: Scope,
    allow_aggregates: bool,
    inside_aggregate: bool,
    aggregates: Vec<Aggregate>,
}

impl Compiler {
    fn new(scope: Scope) -> Self {
        Self {
            scope,
            allow_aggregates: false,
            inside_aggregate: false,
            aggregates: Vec::new(),
        }
    }

    fn expr(&mut self, e: &Expr) -> Result<Ex, QueryError> {
        match e {
            Expr::Literal(v) => Ok(Ex::Lit(v.clone())),
            Expr::Name(n) => self.column(n),
            Expr::Call(name, args) => self.call(name, args),
            Expr::Star => Err(QueryError::new("`*` is only allowed in COUNT(*)")),
            Expr::Not(inner) => Ok(Ex::Not(Box::new(self.expr(inner)?))),
            Expr::Tuple(items) => Ok(Ex::Tuple(
                items
                    .iter()
                    .map(|i| self.expr(i))
                    .collect::<Result<_, _>>()?,
            )),
            Expr::Binary(BinOp::Match, l, r) => self.search(l, r),
            Expr::Binary(op, l, r) => Ok(Ex::Bin(
                *op,
                Box::new(self.expr(l)?),
                Box::new(self.expr(r)?),
            )),
        }
    }

    fn search(&mut self, l: &Expr, r: &Expr) -> Result<Ex, QueryError> {
        let left = self.expr(l)?;
        if let Expr::Literal(Value::Str(pattern)) = r {
            let re = Regex::new(pattern).map_err(|err| {
                QueryError::new(format!("invalid regular expression `{pattern}`: {err}"))
            })?;
            return Ok(Ex::Search(Box::new(left), re));
        }
        Ok(Ex::Bin(
            BinOp::Match,
            Box::new(left),
            Box::new(self.expr(r)?),
        ))
    }

    fn column(&self, name: &str) -> Result<Ex, QueryError> {
        let found = COLUMNS.iter().find(|(n, _, _)| *n == name);
        match found {
            Some((_, col, on_entries)) if *on_entries || self.scope == Scope::Posting => {
                Ok(Ex::Col(*col))
            }
            Some(_) => Err(QueryError::new(format!(
                "column `{name}` belongs to postings and is not available in FROM"
            ))),
            None => Err(QueryError::new(format!("unknown column `{name}`"))),
        }
    }

    fn call(&mut self, name: &str, args: &[Expr]) -> Result<Ex, QueryError> {
        if let Some((_, fun)) = AGGREGATES.iter().find(|(n, _)| *n == name) {
            return self.aggregate(name, *fun, args);
        }
        let Some((_, fun, arity)) = FUNCTIONS.iter().find(|(n, _, _)| *n == name) else {
            return Err(QueryError::new(format!("unknown function `{name}`")));
        };
        if args.len() != *arity {
            return Err(QueryError::new(format!(
                "{} takes {arity} argument(s), {} given",
                name.to_uppercase(),
                args.len()
            )));
        }
        let args = args
            .iter()
            .map(|a| self.expr(a))
            .collect::<Result<_, _>>()?;
        Ok(Ex::Fun(*fun, args))
    }

    fn aggregate(&mut self, name: &str, fun: AggFun, args: &[Expr]) -> Result<Ex, QueryError> {
        let upper = name.to_uppercase();
        if !self.allow_aggregates {
            return Err(QueryError::new(format!(
                "aggregate function {upper} is not allowed here"
            )));
        }
        if self.inside_aggregate {
            return Err(QueryError::new(format!(
                "aggregate function {upper} cannot be inside another aggregate"
            )));
        }
        let arg = match args {
            [Expr::Star] if fun == AggFun::Count => None,
            [a] => {
                self.inside_aggregate = true;
                let compiled = self.expr(a);
                self.inside_aggregate = false;
                Some(compiled?)
            }
            _ => {
                return Err(QueryError::new(format!(
                    "{upper} takes one argument, {} given",
                    args.len()
                )))
            }
        };
        self.aggregates.push(Aggregate { fun, arg });
        Ok(Ex::Agg(self.aggregates.len() - 1))
    }
}

impl Plan {
    /// Whether the query groups rows.
    pub fn aggregated(&self) -> bool {
        !self.aggregates.is_empty()
    }

    /// Whether the running balance must be kept while reading rows.
    pub fn needs_balance(&self) -> bool {
        self.uses_balance || self.aggregates.iter().any(agg_uses_balance)
    }
}
