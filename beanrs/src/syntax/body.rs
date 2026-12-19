//! The indented lines of a directive: metadata, postings and comments.

use super::ast::{Comments, MetaEntry, Posting};
use super::diagnostic::Code;
use super::names::is_meta_key;
use super::parser::at_body_line;
use super::posting::posting;
use super::scanner::{fail, Scanner, Step};
use super::values::meta_value;

/// What the indented lines of a directive hold.
pub(crate) struct Body {
    pub(crate) meta: Vec<MetaEntry>,
    pub(crate) postings: Vec<Posting>,
    pub(crate) tail_comments: Vec<String>,
}

/// Reads indented lines until a blank line or a line at column 0.
/// Metadata after a posting belongs to that posting.
pub(crate) fn body(sc: &mut Scanner, allow_postings: bool) -> Step<Body> {
    let mut out = Body {
        meta: Vec::new(),
        postings: Vec::new(),
        tail_comments: Vec::new(),
    };
    while at_body_line(sc) {
        sc.skip_blanks();
        body_line(sc, allow_postings, &mut out)?;
    }
    Ok(out)
}

fn body_line(sc: &mut Scanner, allow_postings: bool, out: &mut Body) -> Step<()> {
    if sc.peek() == Some(';') {
        out.tail_comments
            .push(sc.rest_of_line().trim_end().to_owned());
        sc.next_line();
        return Ok(());
    }
    let before = std::mem::take(&mut out.tail_comments);
    if at_meta_key(sc) {
        let entry = meta_entry(sc, before)?;
        match out.postings.last_mut() {
            Some(last) => last.meta.push(entry),
            None => out.meta.push(entry),
        }
        return Ok(());
    }
    if allow_postings {
        out.postings.push(posting(sc, before)?);
        return Ok(());
    }
    fail(
        Code::UnexpectedToken,
        "expected metadata `key: value`",
        sc.here(),
    )
}

fn at_meta_key(sc: &Scanner) -> bool {
    sc.rest()
        .split_once(':')
        .is_some_and(|(key, _)| is_meta_key(key))
}

fn meta_entry(sc: &mut Scanner, before: Vec<String>) -> Step<MetaEntry> {
    let start = sc.pos();
    let key = sc.take_while(|c| c != ':').to_owned();
    sc.eat(':');
    sc.skip_blanks();
    let value = meta_value(sc)?;
    let span = sc.span_from(start);
    let trailing = sc.finish_line()?;
    Ok(MetaEntry {
        key,
        value,
        comments: Comments { before, trailing },
        span,
    })
}
