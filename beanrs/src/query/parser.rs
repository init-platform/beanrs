//! Reading query text into a [`Statement`].

use rust_decimal::Decimal;

use super::ast::{BinOp, Expr, From, Select, Statement, Target};
use super::value::Value;
use super::QueryError;
use crate::syntax::Date;

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Word(String),
    Str(String),
    Int(i64),
    Num(Decimal),
    Date(Date),
    Sym(&'static str),
    End,
}

const SYMBOLS: [&str; 12] = [
    "!=", "<=", ">=", "(", ")", ",", ";", "*", "=", "<", ">", "~",
];

fn lex(text: &str) -> Result<Vec<(Tok, usize)>, QueryError> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i] as char;
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        let start = i;
        let tok = if c == '"' || c == '\'' {
            let (s, next) = lex_string(text, i, c)?;
            i = next;
            Tok::Str(s)
        } else if c.is_ascii_digit() || (c == '-' && next_is_digit(bytes, i)) {
            let (t, next) = lex_number(text, i)?;
            i = next;
            t
        } else if c.is_alphabetic() || c == '_' {
            let end = text[i..]
                .find(|ch: char| !(ch.is_alphanumeric() || ch == '_'))
                .map_or(text.len(), |n| i + n);
            let word = text[i..end].to_owned();
            i = end;
            Tok::Word(word)
        } else if let Some(sym) = SYMBOLS.iter().find(|s| text[i..].starts_with(**s)) {
            i += sym.len();
            Tok::Sym(sym)
        } else {
            return Err(QueryError::at(format!("unexpected character `{c}`"), i));
        };
        out.push((tok, start));
    }
    out.push((Tok::End, text.len()));
    Ok(out)
}

fn next_is_digit(bytes: &[u8], i: usize) -> bool {
    bytes.get(i + 1).is_some_and(u8::is_ascii_digit)
}

fn lex_string(text: &str, start: usize, quote: char) -> Result<(String, usize), QueryError> {
    let mut out = String::new();
    let mut chars = text[start + 1..].char_indices();
    while let Some((n, ch)) = chars.next() {
        match ch {
            '\\' => match chars.next() {
                Some((_, e)) => out.push(e),
                None => break,
            },
            c if c == quote => return Ok((out, start + 1 + n + 1)),
            c => out.push(c),
        }
    }
    Err(QueryError::at("unterminated string", start))
}

fn lex_number(text: &str, start: usize) -> Result<(Tok, usize), QueryError> {
    let rest = &text[start..];
    let date_like = rest.len() >= 10
        && rest.as_bytes()[4] == b'-'
        && rest.as_bytes()[7] == b'-'
        && rest[..10]
            .bytes()
            .enumerate()
            .all(|(k, b)| k == 4 || k == 7 || b.is_ascii_digit());
    if date_like {
        let date = Date::parse_from_str(&rest[..10], "%Y-%m-%d")
            .map_err(|_| QueryError::at(format!("invalid date `{}`", &rest[..10]), start))?;
        return Ok((Tok::Date(date), start + 10));
    }
    let len = rest
        .char_indices()
        .skip(1)
        .find(|(_, c)| !(c.is_ascii_digit() || *c == '.'))
        .map_or(rest.len(), |(n, _)| n);
    let word = &rest[..len];
    let tok = if word.contains('.') {
        let n = word
            .parse::<Decimal>()
            .map_err(|_| QueryError::at(format!("invalid number `{word}`"), start))?;
        Tok::Num(n)
    } else {
        let n = word
            .parse::<i64>()
            .map_err(|_| QueryError::at(format!("invalid number `{word}`"), start))?;
        Tok::Int(n)
    };
    Ok((tok, start + len))
}

const RESERVED: [&str; 17] = [
    "SELECT", "FROM", "WHERE", "GROUP", "ORDER", "BY", "LIMIT", "AS", "AND", "OR", "NOT", "IN",
    "OPEN", "CLOSE", "CLEAR", "ASC", "DESC",
];

fn is_reserved(word: &str) -> bool {
    RESERVED.iter().any(|r| r.eq_ignore_ascii_case(word))
}

/// Parses one statement. A trailing `;` is allowed.
pub fn parse(text: &str) -> Result<Statement, QueryError> {
    let mut p = Parser {
        toks: lex(text)?,
        pos: 0,
    };
    let stmt = p.statement()?;
    p.eat_sym(";");
    match p.peek() {
        Tok::End => Ok(stmt),
        _ => Err(p.error("unexpected text after the statement")),
    }
}

struct Parser {
    toks: Vec<(Tok, usize)>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> &Tok {
        &self.toks[self.pos].0
    }

    fn offset(&self) -> usize {
        self.toks[self.pos].1
    }

    fn advance(&mut self) -> Tok {
        let tok = self.toks[self.pos].0.clone();
        if self.pos + 1 < self.toks.len() {
            self.pos += 1;
        }
        tok
    }

    fn error(&self, message: &str) -> QueryError {
        let found = match self.peek() {
            Tok::End => "end of query".to_owned(),
            Tok::Word(w) => format!("`{w}`"),
            Tok::Sym(s) => format!("`{s}`"),
            _ => "a constant".to_owned(),
        };
        QueryError::at(format!("{message}, found {found}"), self.offset())
    }

    fn is_kw(&self, kw: &str) -> bool {
        matches!(self.peek(), Tok::Word(w) if w.eq_ignore_ascii_case(kw))
    }

    fn eat_kw(&mut self, kw: &str) -> bool {
        let yes = self.is_kw(kw);
        if yes {
            self.advance();
        }
        yes
    }

    fn expect_kw(&mut self, kw: &str) -> Result<(), QueryError> {
        if self.eat_kw(kw) {
            Ok(())
        } else {
            Err(self.error(&format!("expected {kw}")))
        }
    }

    fn eat_sym(&mut self, sym: &str) -> bool {
        let yes = matches!(self.peek(), Tok::Sym(s) if *s == sym);
        if yes {
            self.advance();
        }
        yes
    }

    fn expect_sym(&mut self, sym: &str) -> Result<(), QueryError> {
        if self.eat_sym(sym) {
            Ok(())
        } else {
            Err(self.error(&format!("expected `{sym}`")))
        }
    }

    fn statement(&mut self) -> Result<Statement, QueryError> {
        if self.eat_kw("EXPLAIN") {
            return Ok(Statement::Explain(Box::new(self.statement()?)));
        }
        if self.eat_kw("SELECT") {
            return Ok(Statement::Select(self.select()?));
        }
        if self.eat_kw("JOURNAL") {
            let account = match self.peek().clone() {
                Tok::Str(s) => {
                    self.advance();
                    Some(s)
                }
                _ => None,
            };
            let at = self.at()?;
            let from = self.from()?;
            return Ok(Statement::Journal { account, at, from });
        }
        if self.eat_kw("BALANCES") {
            let at = self.at()?;
            let from = self.from()?;
            return Ok(Statement::Balances { at, from });
        }
        if self.eat_kw("PRINT") {
            return Ok(Statement::Print { from: self.from()? });
        }
        Err(self.error("expected SELECT, JOURNAL, BALANCES, PRINT or EXPLAIN"))
    }

    fn at(&mut self) -> Result<Option<String>, QueryError> {
        if !self.eat_kw("AT") {
            return Ok(None);
        }
        match self.advance() {
            Tok::Word(w) => Ok(Some(w.to_lowercase())),
            _ => Err(QueryError::at(
                "expected a function name after AT",
                self.offset(),
            )),
        }
    }

    fn select(&mut self) -> Result<Select, QueryError> {
        let mut s = Select {
            distinct: self.eat_kw("DISTINCT"),
            ..Select::default()
        };
        s.targets = if self.eat_sym("*") {
            None
        } else {
            Some(self.targets()?)
        };
        s.from = self.from()?;
        if self.eat_kw("WHERE") {
            s.filter = Some(self.expr()?);
        }
        if self.eat_kw("GROUP") {
            self.expect_kw("BY")?;
            s.group_by = self.list(|p| p.expr())?;
        }
        if self.eat_kw("ORDER") {
            self.expect_kw("BY")?;
            s.order_by = self.list(|p| {
                let e = p.expr()?;
                let desc = p.eat_kw("DESC");
                if !desc {
                    p.eat_kw("ASC");
                }
                Ok((e, desc))
            })?;
        }
        if self.eat_kw("LIMIT") {
            match self.advance() {
                Tok::Int(n) if n >= 0 => s.limit = Some(n as usize),
                _ => {
                    return Err(QueryError::at(
                        "expected a number after LIMIT",
                        self.offset(),
                    ))
                }
            }
        }
        Ok(s)
    }

    fn list<T>(
        &mut self,
        mut item: impl FnMut(&mut Self) -> Result<T, QueryError>,
    ) -> Result<Vec<T>, QueryError> {
        let mut out = vec![item(self)?];
        while self.eat_sym(",") {
            out.push(item(self)?);
        }
        Ok(out)
    }

    fn targets(&mut self) -> Result<Vec<Target>, QueryError> {
        self.list(|p| {
            let expr = p.expr()?;
            let alias = if p.eat_kw("AS") {
                match p.advance() {
                    Tok::Word(w) => Some(w.to_lowercase()),
                    _ => return Err(QueryError::at("expected a name after AS", p.offset())),
                }
            } else {
                None
            };
            Ok(Target { expr, alias })
        })
    }

    fn from(&mut self) -> Result<Option<From>, QueryError> {
        if !self.eat_kw("FROM") {
            return Ok(None);
        }
        let mut f = From::default();
        let starts_operator = self.is_kw("OPEN") || self.is_kw("CLOSE") || self.is_kw("CLEAR");
        let ends = matches!(self.peek(), Tok::End | Tok::Sym(";")) || self.is_clause();
        if !starts_operator && !ends {
            f.filter = Some(self.expr()?);
        }
        if self.eat_kw("OPEN") {
            self.expect_kw("ON")?;
            f.open = Some(self.date()?);
        }
        if self.eat_kw("CLOSE") {
            f.close = Some(if self.eat_kw("ON") {
                Some(self.date()?)
            } else {
                None
            });
        }
        f.clear = self.eat_kw("CLEAR");
        Ok(Some(f))
    }

    fn is_clause(&self) -> bool {
        ["WHERE", "GROUP", "ORDER", "LIMIT"]
            .iter()
            .any(|k| self.is_kw(k))
    }

    fn date(&mut self) -> Result<Date, QueryError> {
        match self.advance() {
            Tok::Date(d) => Ok(d),
            _ => Err(QueryError::at("expected a date", self.offset())),
        }
    }

    fn expr(&mut self) -> Result<Expr, QueryError> {
        let mut left = self.and()?;
        while self.eat_kw("OR") {
            let right = self.and()?;
            left = Expr::Binary(BinOp::Or, Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn and(&mut self) -> Result<Expr, QueryError> {
        let mut left = self.not()?;
        while self.eat_kw("AND") {
            let right = self.not()?;
            left = Expr::Binary(BinOp::And, Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn not(&mut self) -> Result<Expr, QueryError> {
        if self.eat_kw("NOT") {
            return Ok(Expr::Not(Box::new(self.not()?)));
        }
        self.comparison()
    }

    fn comparison(&mut self) -> Result<Expr, QueryError> {
        let left = self.primary()?;
        let op = match self.peek() {
            Tok::Sym("=") => BinOp::Eq,
            Tok::Sym("!=") => BinOp::Ne,
            Tok::Sym("<") => BinOp::Lt,
            Tok::Sym("<=") => BinOp::Le,
            Tok::Sym(">") => BinOp::Gt,
            Tok::Sym(">=") => BinOp::Ge,
            Tok::Sym("~") => BinOp::Match,
            Tok::Word(w) if w.eq_ignore_ascii_case("IN") => BinOp::In,
            _ => return Ok(left),
        };
        self.advance();
        let right = self.primary()?;
        Ok(Expr::Binary(op, Box::new(left), Box::new(right)))
    }

    fn primary(&mut self) -> Result<Expr, QueryError> {
        let expr = match self.peek().clone() {
            Tok::Str(s) => Expr::Literal(Value::Str(s)),
            Tok::Int(n) => Expr::Literal(Value::Int(n)),
            Tok::Num(n) => Expr::Literal(Value::Number(n)),
            Tok::Date(d) => Expr::Literal(Value::Date(d)),
            Tok::Sym("(") => {
                self.advance();
                return self.parenthesised();
            }
            Tok::Word(w) if !is_reserved(&w) => {
                self.advance();
                return self.word(w);
            }
            _ => return Err(self.error("expected an expression")),
        };
        self.advance();
        Ok(expr)
    }

    fn parenthesised(&mut self) -> Result<Expr, QueryError> {
        let first = self.expr()?;
        if self.eat_sym(")") {
            return Ok(first);
        }
        let mut items = vec![first];
        while self.eat_sym(",") {
            items.push(self.expr()?);
        }
        self.expect_sym(")")?;
        Ok(Expr::Tuple(items))
    }

    fn word(&mut self, w: String) -> Result<Expr, QueryError> {
        let upper = w.to_uppercase();
        match upper.as_str() {
            "TRUE" => return Ok(Expr::Literal(Value::Bool(true))),
            "FALSE" => return Ok(Expr::Literal(Value::Bool(false))),
            "NULL" => return Ok(Expr::Literal(Value::Null)),
            _ => {}
        }
        if !self.eat_sym("(") {
            return Ok(Expr::Name(w.to_lowercase()));
        }
        let mut args = Vec::new();
        if self.eat_sym("*") {
            args.push(Expr::Star);
        } else if !matches!(self.peek(), Tok::Sym(")")) {
            args = self.list(|p| p.expr())?;
        }
        self.expect_sym(")")?;
        Ok(Expr::Call(w.to_lowercase(), args))
    }
}
