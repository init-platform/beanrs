//! The file parser: splits text into top-level items and recovers after errors.

use super::ast::{Item, ItemKind};
use super::diagnostic::{Code, Diagnostic};
use super::directive::{dated, undated};
use super::scanner::{fail, Scanner, Step};
use super::{Span, SyntaxFile};

/// Parses one file. Never fails: problems become [`Diagnostic`]s and the
/// text they cover is kept as [`ItemKind::Invalid`].
pub fn parse(src: &str) -> SyntaxFile {
    let mut sc = Scanner::new(src);
    let mut items = Vec::new();
    let mut diagnostics = Vec::new();
    while !sc.eof() {
        let (item, problem) = item(&mut sc);
        items.push(item);
        diagnostics.extend(problem);
    }
    SyntaxFile { items, diagnostics }
}

fn item(sc: &mut Scanner) -> (Item, Option<Diagnostic>) {
    let start = sc.pos();
    match line(sc) {
        Ok(kind) => (
            Item {
                kind,
                span: content_span(sc, start),
            },
            None,
        ),
        Err(problem) => {
            skip_rest_of_directive(sc);
            let span = content_span(sc, start);
            let text = sc.src()[span.start..span.end].to_owned();
            (
                Item {
                    kind: ItemKind::Invalid(text),
                    span,
                },
                Some(*problem),
            )
        }
    }
}

/// The span from `start` to the cursor, without the final line break.
fn content_span(sc: &Scanner, start: usize) -> Span {
    let text = &sc.src()[start..sc.pos()];
    let text = text.strip_suffix('\n').unwrap_or(text);
    let text = text.strip_suffix('\r').unwrap_or(text);
    Span::new(start, start + text.len())
}

fn line(sc: &mut Scanner) -> Step<ItemKind> {
    let raw = sc.rest_of_line();
    let first = raw.chars().next();
    match first {
        _ if raw.trim().is_empty() => Ok(whole_line(sc, |_| ItemKind::Blank)),
        Some(' ' | '\t') => indented_line(sc),
        Some(';') => Ok(whole_line(sc, ItemKind::Comment)),
        Some('0'..='9') => dated(sc).map(|d| ItemKind::Dated(Box::new(d))),
        Some(c) if c.is_alphanumeric() => undated(sc),
        _ => Ok(whole_line(sc, ItemKind::Ignored)),
    }
}

fn whole_line(sc: &mut Scanner, make: fn(String) -> ItemKind) -> ItemKind {
    let text = sc.rest_of_line().to_owned();
    sc.next_line();
    make(text)
}

fn indented_line(sc: &mut Scanner) -> Step<ItemKind> {
    if sc.rest_of_line().trim_start().starts_with(';') {
        return Ok(whole_line(sc, ItemKind::Comment));
    }
    let span = Span::new(sc.pos(), sc.line_end());
    fail(
        Code::StrayIndentedLine,
        "indented line outside of a directive",
        span,
    )
}

/// After an error: skips the rest of the line and the indented lines below it.
fn skip_rest_of_directive(sc: &mut Scanner) {
    sc.next_line();
    while at_body_line(sc) {
        sc.next_line();
    }
}

/// Whether the cursor is at the start of an indented, non-blank line.
pub(crate) fn at_body_line(sc: &Scanner) -> bool {
    matches!(sc.peek(), Some(' ' | '\t')) && !sc.rest_of_line().trim().is_empty()
}
