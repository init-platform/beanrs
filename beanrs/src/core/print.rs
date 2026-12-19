//! Printing complete directives as Beancount text.
//!
//! Unlike the syntax formatter, which keeps the text as written, this prints
//! what the journal means: interpolated numbers, booked lots, generated
//! directives. The output parses again into the same directives.

use super::amount::Amount;
use super::directive::{Cost, CustomValue, Directive, Kind, Meta, MetaValue, Posting, Transaction};
use crate::syntax::{Link, Tag};

/// Prints directives one after another, separated by blank lines.
pub fn print(directives: &[Directive]) -> String {
    directives
        .iter()
        .map(print_directive)
        .collect::<Vec<_>>()
        .join("\n")
}

/// Prints one directive, with its metadata, ending with a newline.
pub fn print_directive(directive: &Directive) -> String {
    let mut lines = vec![format!("{} {}", directive.date, header(&directive.kind))];
    lines.extend(meta_lines(&directive.meta, "  "));
    if let Kind::Transaction(txn) = &directive.kind {
        for posting in &txn.postings {
            lines.push(format!("  {}", posting_line(posting)));
            lines.extend(meta_lines(&posting.meta, "    "));
        }
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

fn header(kind: &Kind) -> String {
    match kind {
        Kind::Open {
            account,
            currencies,
            booking,
        } => {
            let mut words = vec![format!("open {account}")];
            if !currencies.is_empty() {
                let list: Vec<&str> = currencies.iter().map(|c| c.as_str()).collect();
                words.push(list.join(","));
            }
            if let Some(b) = booking {
                words.push(quote(b.name()));
            }
            words.join(" ")
        }
        Kind::Close { account } => format!("close {account}"),
        Kind::Commodity { currency } => format!("commodity {currency}"),
        Kind::Balance {
            account,
            amount,
            tolerance,
        } => match tolerance {
            Some(t) => format!(
                "balance {account} {} ~ {t} {}",
                amount.number, amount.currency
            ),
            None => format!("balance {account} {amount}"),
        },
        Kind::Pad { account, source } => format!("pad {account} {source}"),
        Kind::Note { account, text } => format!("note {account} {}", quote(text)),
        Kind::Document {
            account,
            path,
            tags,
            links,
        } => format!(
            "document {account} {}{}",
            quote(path),
            tags_links(tags, links)
        ),
        Kind::Price { currency, amount } => format!("price {currency} {amount}"),
        Kind::Event { name, value } => format!("event {} {}", quote(name), quote(value)),
        Kind::Query { name, sql } => format!("query {} {}", quote(name), quote(sql)),
        Kind::Custom { name, values } => {
            let mut words = vec![format!("custom {}", quote(name))];
            words.extend(values.iter().map(custom_value));
            words.join(" ")
        }
        Kind::Transaction(txn) => txn_header(txn),
    }
}

fn txn_header(txn: &Transaction) -> String {
    let mut out = txn.flag.to_string();
    match (&txn.payee, &txn.narration) {
        (Some(p), n) => {
            out.push_str(&format!(
                " {} {}",
                quote(p),
                quote(n.as_deref().unwrap_or(""))
            ));
        }
        (None, Some(n)) => out.push_str(&format!(" {}", quote(n))),
        (None, None) => {}
    }
    out.push_str(&tags_links(&txn.tags, &txn.links));
    out
}

fn tags_links(tags: &[Tag], links: &[Link]) -> String {
    let mut out = String::new();
    for tag in tags {
        out.push_str(&format!(" #{tag}"));
    }
    for link in links {
        out.push_str(&format!(" ^{link}"));
    }
    out
}

fn posting_line(posting: &Posting) -> String {
    let mut out = String::new();
    if let Some(flag) = posting.flag {
        out.push_str(&format!("{flag} "));
    }
    out.push_str(&format!("{}  {}", posting.account, posting.units));
    if let Some(cost) = &posting.cost {
        out.push_str(&format!(" {}", cost_text(cost)));
    }
    if let Some(price) = &posting.price {
        out.push_str(&format!(" @ {price}"));
    }
    out
}

/// A lot written in braces: `{1.35 CAD, 2014-01-01, "label"}`.
pub fn cost_text(cost: &Cost) -> String {
    let mut parts = vec![
        format!("{} {}", cost.number, cost.currency),
        cost.date.to_string(),
    ];
    if let Some(label) = &cost.label {
        parts.push(quote(label));
    }
    format!("{{{}}}", parts.join(", "))
}

fn meta_lines(meta: &Meta, indent: &str) -> Vec<String> {
    meta.0
        .iter()
        .map(|(key, value)| match meta_value(value) {
            Some(text) => format!("{indent}{key}: {text}"),
            None => format!("{indent}{key}:"),
        })
        .collect()
}

fn meta_value(value: &MetaValue) -> Option<String> {
    Some(match value {
        MetaValue::Empty => return None,
        MetaValue::String(s) => quote(s),
        MetaValue::Account(a) => a.to_string(),
        MetaValue::Currency(c) => c.to_string(),
        MetaValue::Date(d) => d.to_string(),
        MetaValue::Tag(t) => format!("#{t}"),
        MetaValue::Link(l) => format!("^{l}"),
        MetaValue::Bool(b) => bool_word(*b).to_owned(),
        MetaValue::Number(n) => n.to_string(),
        MetaValue::Amount(a) => amount(a),
    })
}

fn custom_value(value: &CustomValue) -> String {
    match value {
        CustomValue::String(s) => quote(s),
        CustomValue::Date(d) => d.to_string(),
        CustomValue::Bool(b) => bool_word(*b).to_owned(),
        CustomValue::Account(a) => a.to_string(),
        CustomValue::Number(n) => n.to_string(),
        CustomValue::Amount(a) => amount(a),
    }
}

fn amount(a: &Amount) -> String {
    a.to_string()
}

fn bool_word(b: bool) -> &'static str {
    if b {
        "TRUE"
    } else {
        "FALSE"
    }
}

fn quote(text: &str) -> String {
    let escaped = text.replace('\\', "\\\\").replace('"', "\\\"");
    format!("\"{escaped}\"")
}
