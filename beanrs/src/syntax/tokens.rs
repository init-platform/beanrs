//! Reading single tokens: dates, names, strings, numbers, tags and links.

use std::str::FromStr;

use rust_decimal::Decimal;

use super::ast::{BinaryOp, Date, Expr};
use super::diagnostic::Code;
use super::names::{is_tag_char, Account, Currency, Link, Tag};
use super::scanner::{fail, Scanner, Step};

/// Whether the text at the cursor has the shape `YYYY-MM-DD` or `YYYY/MM/DD`.
pub(crate) fn at_date(sc: &Scanner) -> bool {
    let b = sc.rest().as_bytes();
    let digits = |r: std::ops::Range<usize>| {
        r.into_iter()
            .all(|i| b.get(i).is_some_and(u8::is_ascii_digit))
    };
    let sep = b.get(4).copied().filter(|c| *c == b'-' || *c == b'/');
    sep.is_some_and(|s| digits(0..4) && digits(5..7) && b.get(7) == Some(&s) && digits(8..10))
}

pub(crate) fn date(sc: &mut Scanner) -> Step<Date> {
    let start = sc.pos();
    if !at_date(sc) {
        return fail(Code::InvalidDate, "expected a date YYYY-MM-DD", sc.here());
    }
    let text = &sc.rest()[..10];
    sc.set_pos(start + 10);
    let (y, m, d) = (&text[0..4], &text[5..7], &text[8..10]);
    let ymd = (y.parse().ok(), m.parse().ok(), d.parse().ok());
    let parsed = match ymd {
        (Some(y), Some(m), Some(d)) => Date::from_ymd_opt(y, m, d),
        _ => None,
    };
    match parsed {
        Some(date) => Ok(date),
        None => fail(
            Code::InvalidDate,
            format!("no such date: {text}"),
            sc.span_from(start),
        ),
    }
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, ':' | '-' | '_' | '.' | '\'')
}

/// Reads a run of name characters (account, currency or keyword).
pub(crate) fn word<'a>(sc: &mut Scanner<'a>) -> &'a str {
    sc.take_while(is_word_char)
}

/// Peeks at the next word without moving.
pub(crate) fn peek_word<'a>(sc: &Scanner<'a>) -> &'a str {
    let rest = sc.rest();
    let len = rest.find(|c: char| !is_word_char(c)).unwrap_or(rest.len());
    &rest[..len]
}

pub(crate) fn account(sc: &mut Scanner) -> Step<Account> {
    let start = sc.pos();
    let text = word(sc);
    match Account::parse(text) {
        Some(account) => Ok(account),
        None if text.is_empty() => fail(Code::UnexpectedToken, "expected an account", sc.here()),
        None => fail(
            Code::InvalidAccount,
            format!("invalid account name: {text}"),
            sc.span_from(start),
        ),
    }
}

pub(crate) fn currency(sc: &mut Scanner) -> Step<Currency> {
    let start = sc.pos();
    let text = word(sc);
    match Currency::parse(text) {
        Some(currency) => Ok(currency),
        None if text.is_empty() => fail(Code::UnexpectedToken, "expected a currency", sc.here()),
        None => fail(
            Code::InvalidCurrency,
            format!("invalid currency name: {text}"),
            sc.span_from(start),
        ),
    }
}

/// Whether the next word could be a currency (starts with an uppercase ASCII letter, no `:`).
pub(crate) fn at_currency(sc: &Scanner) -> bool {
    let w = peek_word(sc);
    w.starts_with(|c: char| c.is_ascii_uppercase()) && !w.contains(':')
}

/// Whether the next word looks like an account (contains `:`).
pub(crate) fn at_account(sc: &Scanner) -> bool {
    let w = peek_word(sc);
    w.contains(':') && w.starts_with(|c: char| c.is_uppercase())
}

pub(crate) fn string(sc: &mut Scanner) -> Step<String> {
    let start = sc.pos();
    if !sc.eat('"') {
        return fail(
            Code::UnexpectedToken,
            "expected a string in double quotes",
            sc.here(),
        );
    }
    let mut out = String::new();
    loop {
        match sc.bump() {
            Some('"') => return Ok(out),
            Some('\\') => out.push_str(&escape(sc.bump())),
            Some(c) => out.push(c),
            None => {
                return fail(
                    Code::UnterminatedString,
                    "string has no closing quote",
                    sc.span_from(start),
                )
            }
        }
    }
}

fn escape(next: Option<char>) -> String {
    match next {
        Some(c @ ('"' | '\\')) => c.to_string(),
        Some(c) => format!("\\{c}"),
        None => "\\".to_owned(),
    }
}

pub(crate) fn tag(sc: &mut Scanner) -> Step<Tag> {
    let start = sc.pos();
    sc.eat('#');
    let name = sc.take_while(is_tag_char);
    Tag::parse(name).map_or_else(
        || {
            fail(
                Code::UnexpectedToken,
                "expected a tag name after #",
                sc.span_from(start),
            )
        },
        Ok,
    )
}

pub(crate) fn link(sc: &mut Scanner) -> Step<Link> {
    let start = sc.pos();
    sc.eat('^');
    let name = sc.take_while(is_tag_char);
    Link::parse(name).map_or_else(
        || {
            fail(
                Code::UnexpectedToken,
                "expected a link name after ^",
                sc.span_from(start),
            )
        },
        Ok,
    )
}

/// Whether an expression can start at the cursor.
pub(crate) fn at_expr(sc: &Scanner) -> bool {
    matches!(sc.peek(), Some('0'..='9' | '-' | '+' | '(' | '.'))
}

/// Reads an arithmetic expression: `+ -` over `* /` over unary signs and groups.
pub(crate) fn expr(sc: &mut Scanner) -> Step<Expr> {
    let mut left = term(sc)?;
    while let Some(op) = next_op(sc, &[BinaryOp::Add, BinaryOp::Sub]) {
        left = Expr::Binary(Box::new(left), op, Box::new(term(sc)?));
    }
    Ok(left)
}

fn term(sc: &mut Scanner) -> Step<Expr> {
    let mut left = factor(sc)?;
    while let Some(op) = next_op(sc, &[BinaryOp::Mul, BinaryOp::Div]) {
        left = Expr::Binary(Box::new(left), op, Box::new(factor(sc)?));
    }
    Ok(left)
}

/// Consumes an operator from `ops` (with blanks around it) followed by an operand start.
fn next_op(sc: &mut Scanner, ops: &[BinaryOp]) -> Option<BinaryOp> {
    let save = sc.pos();
    sc.skip_blanks();
    let op = ops
        .iter()
        .copied()
        .find(|op| sc.peek() == Some(op.symbol()));
    let ok = op.is_some_and(|_| {
        sc.bump();
        sc.skip_blanks();
        at_expr(sc)
    });
    if !ok {
        sc.set_pos(save);
    }
    op.filter(|_| ok)
}

fn factor(sc: &mut Scanner) -> Step<Expr> {
    sc.skip_blanks();
    match (sc.peek(), sc.peek_second()) {
        (Some('-'), Some('0'..='9' | '.')) => {
            sc.bump();
            literal(sc).map(|n| Expr::Number(-n))
        }
        (Some('-'), _) => signed(sc, Expr::Neg),
        (Some('+'), _) => signed(sc, Expr::Pos),
        (Some('('), _) => group(sc),
        _ => literal(sc).map(Expr::Number),
    }
}

fn signed(sc: &mut Scanner, wrap: fn(Box<Expr>) -> Expr) -> Step<Expr> {
    sc.bump();
    factor(sc).map(|e| wrap(Box::new(e)))
}

fn group(sc: &mut Scanner) -> Step<Expr> {
    sc.bump();
    let inner = expr(sc)?;
    sc.skip_blanks();
    if !sc.eat(')') {
        return fail(
            Code::InvalidNumber,
            "expected ) to close the group",
            sc.here(),
        );
    }
    Ok(Expr::Group(Box::new(inner)))
}

fn literal(sc: &mut Scanner) -> Step<Decimal> {
    let start = sc.pos();
    sc.take_while(|c| c.is_ascii_digit());
    if sc.peek() == Some('.') && sc.peek_second().is_some_and(|c| c.is_ascii_digit()) {
        sc.bump();
        sc.take_while(|c| c.is_ascii_digit());
    }
    let text = &sc.src()[start..sc.pos()];
    if text.is_empty() {
        return fail(Code::InvalidNumber, "expected a number", sc.here());
    }
    Decimal::from_str(text).or_else(|_| {
        fail(
            Code::InvalidNumber,
            format!("number out of range: {text}"),
            sc.span_from(start),
        )
    })
}
