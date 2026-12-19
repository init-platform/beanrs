//! Directive lines: the date, the keyword or flag and the arguments.

use super::ast::{Booking, Dated, DatedKind, ItemKind, Transaction, Undated};
use super::body::body;
use super::diagnostic::Code;
use super::names::{Currency, Flag, Link, Tag};
use super::scanner::{fail, Scanner, Step};
use super::tokens::{
    account, at_currency, at_expr, currency, date, expr, link, peek_word, string, tag, word,
};
use super::values::custom_values;

/// Reads a dated directive with its indented body.
pub(crate) fn dated(sc: &mut Scanner) -> Step<Dated> {
    let date = date(sc)?;
    require_blank(sc)?;
    let header = header(sc)?;
    let comment = sc.finish_line()?;
    let body = body(sc, matches!(header, Header::Txn(_)))?;
    let kind = header.into_kind(body.postings);
    Ok(Dated {
        date,
        kind,
        meta: body.meta,
        comment,
        tail_comments: body.tail_comments,
    })
}

/// The first line of a dated directive; postings are added from the body.
enum Header {
    Txn(Transaction),
    Other(DatedKind),
}

impl Header {
    fn into_kind(self, postings: Vec<super::ast::Posting>) -> DatedKind {
        match self {
            Header::Txn(txn) => DatedKind::Transaction(Transaction { postings, ..txn }),
            Header::Other(kind) => kind,
        }
    }
}

fn require_blank(sc: &mut Scanner) -> Step<()> {
    if sc.skip_blanks() {
        return Ok(());
    }
    fail(Code::UnexpectedToken, "expected a space", sc.here())
}

fn header(sc: &mut Scanner) -> Step<Header> {
    let keyword = peek_word(sc);
    if keyword == "txn" {
        word(sc);
        return transaction(sc, Flag::OK, true).map(Header::Txn);
    }
    if let Some(flag) = flag_at(sc) {
        sc.bump();
        return transaction(sc, flag, false).map(Header::Txn);
    }
    let start = sc.pos();
    word(sc);
    sc.skip_blanks();
    keyword_directive(sc, keyword, start).map(Header::Other)
}

/// A flag character followed by a blank or the end of the line.
pub(crate) fn flag_at(sc: &Scanner) -> Option<Flag> {
    let next_ok = matches!(sc.peek_second(), None | Some(' ' | '\t' | '\n' | '\r'));
    sc.peek().and_then(Flag::parse).filter(|_| next_ok)
}

fn keyword_directive(sc: &mut Scanner, keyword: &str, start: usize) -> Step<DatedKind> {
    match keyword {
        "open" => open(sc),
        "close" => Ok(DatedKind::Close {
            account: account(sc)?,
        }),
        "commodity" => Ok(DatedKind::Commodity {
            currency: currency(sc)?,
        }),
        "balance" => balance(sc),
        "pad" => pad(sc),
        "note" => note(sc),
        "document" => document(sc),
        "price" => price(sc),
        "event" => two_strings(sc, |name, value| DatedKind::Event { name, value }),
        "query" => two_strings(sc, |name, sql| DatedKind::Query { name, sql }),
        "custom" => custom(sc),
        _ => fail(
            Code::UnknownDirective,
            format!("unknown directive: {keyword}"),
            sc.span_from(start),
        ),
    }
}

fn transaction(sc: &mut Scanner, flag: Flag, txn_keyword: bool) -> Step<Transaction> {
    let mut strings = Vec::new();
    let (tags, links) = tags_and_links(sc, Some(&mut strings))?;
    let start = sc.pos();
    let (payee, narration) = match strings.len() {
        0 => (None, None),
        1 => (None, strings.pop()),
        2 => (strings.first().cloned(), strings.pop()),
        _ => {
            return fail(
                Code::UnexpectedToken,
                "a transaction has at most two strings: payee and narration",
                sc.span_from(start),
            )
        }
    };
    Ok(Transaction {
        flag,
        txn_keyword,
        payee,
        narration,
        tags,
        links,
        postings: Vec::new(),
    })
}

/// Reads tags, links and, when `strings` is given, strings until the end of the line.
fn tags_and_links(
    sc: &mut Scanner,
    mut strings: Option<&mut Vec<String>>,
) -> Step<(Vec<Tag>, Vec<Link>)> {
    let (mut tags, mut links) = (Vec::new(), Vec::new());
    loop {
        sc.skip_blanks();
        if sc.at_line_end() {
            break;
        }
        match (sc.peek(), strings.as_deref_mut()) {
            (Some('#'), _) => tags.push(tag(sc)?),
            (Some('^'), _) => links.push(link(sc)?),
            (Some('"'), Some(list)) => list.push(string(sc)?),
            _ => {
                return fail(
                    Code::UnexpectedToken,
                    "unexpected text on the directive line",
                    sc.here(),
                )
            }
        }
    }
    Ok((tags, links))
}

fn open(sc: &mut Scanner) -> Step<DatedKind> {
    let account = account(sc)?;
    sc.skip_blanks();
    let currencies = currency_list(sc)?;
    sc.skip_blanks();
    let booking = match sc.peek() {
        Some('"') => Some(booking(sc)?),
        _ => None,
    };
    Ok(DatedKind::Open {
        account,
        currencies,
        booking,
    })
}

fn currency_list(sc: &mut Scanner) -> Step<Vec<Currency>> {
    if !at_currency(sc) {
        return Ok(Vec::new());
    }
    let mut list = vec![currency(sc)?];
    while eat_comma(sc) {
        sc.skip_blanks();
        list.push(currency(sc)?);
    }
    Ok(list)
}

fn eat_comma(sc: &mut Scanner) -> bool {
    let save = sc.pos();
    sc.skip_blanks();
    let hit = sc.eat(',');
    if !hit {
        sc.set_pos(save);
    }
    hit
}

fn booking(sc: &mut Scanner) -> Step<Booking> {
    let start = sc.pos();
    let name = string(sc)?;
    Booking::parse(&name).map_or_else(
        || {
            fail(
                Code::UnknownBooking,
                format!("unknown booking method: {name}"),
                sc.span_from(start),
            )
        },
        Ok,
    )
}

fn balance(sc: &mut Scanner) -> Step<DatedKind> {
    let account = account(sc)?;
    sc.skip_blanks();
    let number = expr(sc)?;
    sc.skip_blanks();
    let tolerance = match sc.eat('~') {
        true => Some(expr(sc)?),
        false => None,
    };
    sc.skip_blanks();
    Ok(DatedKind::Balance {
        account,
        number,
        tolerance,
        currency: currency(sc)?,
    })
}

fn pad(sc: &mut Scanner) -> Step<DatedKind> {
    let account = account(sc)?;
    sc.skip_blanks();
    Ok(DatedKind::Pad {
        account,
        source: account_after_blanks(sc)?,
    })
}

fn account_after_blanks(sc: &mut Scanner) -> Step<super::names::Account> {
    sc.skip_blanks();
    account(sc)
}

fn note(sc: &mut Scanner) -> Step<DatedKind> {
    let account = account(sc)?;
    sc.skip_blanks();
    Ok(DatedKind::Note {
        account,
        text: string(sc)?,
    })
}

fn document(sc: &mut Scanner) -> Step<DatedKind> {
    let account = account(sc)?;
    sc.skip_blanks();
    let path = string(sc)?;
    let (tags, links) = tags_and_links(sc, None)?;
    Ok(DatedKind::Document {
        account,
        path,
        tags,
        links,
    })
}

fn price(sc: &mut Scanner) -> Step<DatedKind> {
    let currency = currency(sc)?;
    sc.skip_blanks();
    if !at_expr(sc) {
        return fail(Code::InvalidNumber, "expected the price number", sc.here());
    }
    let number = expr(sc)?;
    sc.skip_blanks();
    Ok(DatedKind::Price {
        currency,
        number,
        quote: super::tokens::currency(sc)?,
    })
}

fn two_strings(sc: &mut Scanner, make: fn(String, String) -> DatedKind) -> Step<DatedKind> {
    let first = string(sc)?;
    sc.skip_blanks();
    Ok(make(first, string(sc)?))
}

fn custom(sc: &mut Scanner) -> Step<DatedKind> {
    let name = string(sc)?;
    Ok(DatedKind::Custom {
        name,
        values: custom_values(sc)?,
    })
}

/// Reads an undated directive: `option`, `plugin`, `include`, `pushtag`, `poptag`.
pub(crate) fn undated(sc: &mut Scanner) -> Step<ItemKind> {
    let start = sc.pos();
    let keyword = word(sc);
    sc.skip_blanks();
    let directive = match keyword {
        "option" => option(sc)?,
        "plugin" => plugin(sc)?,
        "include" => Undated::Include { path: string(sc)? },
        "pushtag" => Undated::PushTag(tag(sc)?),
        "poptag" => Undated::PopTag(tag(sc)?),
        _ => {
            let message = format!("unknown directive: {keyword}");
            return fail(Code::UnknownDirective, message, sc.span_from(start));
        }
    };
    let comment = sc.finish_line()?;
    Ok(ItemKind::Undated(directive, comment))
}

fn option(sc: &mut Scanner) -> Step<Undated> {
    let name = string(sc)?;
    sc.skip_blanks();
    Ok(Undated::Option {
        name,
        value: string(sc)?,
    })
}

fn plugin(sc: &mut Scanner) -> Step<Undated> {
    let name = string(sc)?;
    sc.skip_blanks();
    let config = match sc.peek() {
        Some('"') => Some(string(sc)?),
        _ => None,
    };
    Ok(Undated::Plugin { name, config })
}
