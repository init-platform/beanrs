//! Statements of the query language as written, and their canonical text.

use super::value::Value;
use crate::syntax::Date;

/// A parsed statement.
#[derive(Debug, Clone, PartialEq)]
pub enum Statement {
    /// `SELECT …`
    Select(Select),
    /// `JOURNAL ["regex"] [AT function] [FROM …]`
    Journal {
        /// Accounts to show, as a regular expression.
        account: Option<String>,
        /// Function applied to amounts, such as `COST`.
        at: Option<String>,
        /// Entry filter.
        from: Option<From>,
    },
    /// `BALANCES [AT function] [FROM …]`
    Balances {
        /// Function applied to balances, such as `COST`.
        at: Option<String>,
        /// Entry filter.
        from: Option<From>,
    },
    /// `PRINT [FROM …]`
    Print {
        /// Entry filter.
        from: Option<From>,
    },
    /// `EXPLAIN statement`
    Explain(Box<Statement>),
}

/// A `SELECT` statement.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Select {
    /// `DISTINCT` was written.
    pub distinct: bool,
    /// The targets; `None` for `*`.
    pub targets: Option<Vec<Target>>,
    /// The `FROM` clause.
    pub from: Option<From>,
    /// The `WHERE` clause.
    pub filter: Option<Expr>,
    /// `GROUP BY` items.
    pub group_by: Vec<Expr>,
    /// `ORDER BY` items, with `true` for `DESC`.
    pub order_by: Vec<(Expr, bool)>,
    /// `LIMIT`.
    pub limit: Option<usize>,
}

/// One target with its optional `AS` name.
#[derive(Debug, Clone, PartialEq)]
pub struct Target {
    /// The expression.
    pub expr: Expr,
    /// The name given with `AS`.
    pub alias: Option<String>,
}

/// The `FROM` clause: an entry filter and the period operators.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct From {
    /// Filter on whole entries.
    pub filter: Option<Expr>,
    /// `OPEN ON date`.
    pub open: Option<Date>,
    /// `CLOSE [ON date]`; the inner `None` means after the last entry.
    pub close: Option<Option<Date>>,
    /// `CLEAR`.
    pub clear: bool,
}

/// Binary operators.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    /// `AND`
    And,
    /// `OR`
    Or,
    /// `=`
    Eq,
    /// `!=`
    Ne,
    /// `<`
    Lt,
    /// `<=`
    Le,
    /// `>`
    Gt,
    /// `>=`
    Ge,
    /// `~`, a regular expression search.
    Match,
    /// `IN`
    In,
}

impl BinOp {
    /// The operator as written.
    pub fn text(self) -> &'static str {
        match self {
            BinOp::And => "AND",
            BinOp::Or => "OR",
            BinOp::Eq => "=",
            BinOp::Ne => "!=",
            BinOp::Lt => "<",
            BinOp::Le => "<=",
            BinOp::Gt => ">",
            BinOp::Ge => ">=",
            BinOp::Match => "~",
            BinOp::In => "IN",
        }
    }
}

/// An expression.
#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    /// A constant.
    Literal(Value),
    /// A column, lower-cased.
    Name(String),
    /// A function call, name lower-cased.
    Call(String, Vec<Expr>),
    /// `*` as the argument of `COUNT`.
    Star,
    /// `NOT expr`
    Not(Box<Expr>),
    /// `left op right`
    Binary(BinOp, Box<Expr>, Box<Expr>),
    /// `(a, b, …)`, the right side of `IN`.
    Tuple(Vec<Expr>),
}

/// The canonical text of an expression, also used as a column name.
pub fn render_expr(expr: &Expr) -> String {
    match expr {
        Expr::Literal(v) => render_literal(v),
        Expr::Name(n) => n.clone(),
        Expr::Call(name, args) => {
            let args: Vec<String> = args.iter().map(render_expr).collect();
            format!("{name}({})", args.join(", "))
        }
        Expr::Star => "*".to_owned(),
        Expr::Not(e) => format!("NOT {}", render_operand(e)),
        Expr::Binary(op, l, r) => {
            format!("{} {} {}", render_operand(l), op.text(), render_operand(r))
        }
        Expr::Tuple(items) => {
            let items: Vec<String> = items.iter().map(render_expr).collect();
            format!("({})", items.join(", "))
        }
    }
}

fn render_operand(expr: &Expr) -> String {
    match expr {
        Expr::Binary(..) => format!("({})", render_expr(expr)),
        _ => render_expr(expr),
    }
}

fn render_literal(v: &Value) -> String {
    match v {
        Value::Null => "NULL".to_owned(),
        Value::Str(s) => format!("'{}'", s.replace('\'', "\\'")),
        other => other.to_string(),
    }
}

/// The canonical text of a statement.
pub fn render_statement(stmt: &Statement) -> String {
    match stmt {
        Statement::Select(s) => render_select(s),
        Statement::Journal { account, at, from } => {
            let mut out = "JOURNAL".to_owned();
            if let Some(a) = account {
                out.push_str(&format!(" {}", render_literal(&Value::Str(a.clone()))));
            }
            push_at(&mut out, at);
            push_from(&mut out, from);
            out
        }
        Statement::Balances { at, from } => {
            let mut out = "BALANCES".to_owned();
            push_at(&mut out, at);
            push_from(&mut out, from);
            out
        }
        Statement::Print { from } => {
            let mut out = "PRINT".to_owned();
            push_from(&mut out, from);
            out
        }
        Statement::Explain(inner) => format!("EXPLAIN {}", render_statement(inner)),
    }
}

fn push_at(out: &mut String, at: &Option<String>) {
    if let Some(f) = at {
        out.push_str(&format!(" AT {}", f.to_uppercase()));
    }
}

fn push_from(out: &mut String, from: &Option<From>) {
    let Some(f) = from else { return };
    out.push_str(" FROM");
    if let Some(e) = &f.filter {
        out.push_str(&format!(" {}", render_expr(e)));
    }
    if let Some(d) = f.open {
        out.push_str(&format!(" OPEN ON {d}"));
    }
    match f.close {
        Some(Some(d)) => out.push_str(&format!(" CLOSE ON {d}")),
        Some(None) => out.push_str(" CLOSE"),
        None => {}
    }
    if f.clear {
        out.push_str(" CLEAR");
    }
}

/// The canonical text of a `SELECT` statement.
pub fn render_select(s: &Select) -> String {
    let mut out = "SELECT".to_owned();
    if s.distinct {
        out.push_str(" DISTINCT");
    }
    match &s.targets {
        None => out.push_str(" *"),
        Some(targets) => {
            let parts: Vec<String> = targets
                .iter()
                .map(|t| match &t.alias {
                    Some(a) => format!("{} AS {a}", render_expr(&t.expr)),
                    None => render_expr(&t.expr),
                })
                .collect();
            out.push_str(&format!(" {}", parts.join(", ")));
        }
    }
    push_from(&mut out, &s.from);
    if let Some(w) = &s.filter {
        out.push_str(&format!(" WHERE {}", render_expr(w)));
    }
    if !s.group_by.is_empty() {
        let parts: Vec<String> = s.group_by.iter().map(render_expr).collect();
        out.push_str(&format!(" GROUP BY {}", parts.join(", ")));
    }
    if !s.order_by.is_empty() {
        let parts: Vec<String> = s
            .order_by
            .iter()
            .map(|(e, desc)| {
                let dir = if *desc { " DESC" } else { "" };
                format!("{}{dir}", render_expr(e))
            })
            .collect();
        out.push_str(&format!(" ORDER BY {}", parts.join(", ")));
    }
    if let Some(n) = s.limit {
        out.push_str(&format!(" LIMIT {n}"));
    }
    out
}
