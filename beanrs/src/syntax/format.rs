//! Printing a syntax tree back as canonical Beancount text.
//!
//! Comments, blank lines, ignored lines and text that failed to parse are
//! kept as written. Directives are printed in one canonical layout, with the
//! currencies of all postings in a file aligned to one column.

use super::ast::{
    AmountSpec, Comments, CostSpec, CustomValue, Dated, DatedKind, Expr, Item, ItemKind, MetaEntry,
    MetaValue, Posting, PriceSpec, Transaction, Undated,
};
use super::names::{Link, Tag};
use super::SyntaxFile;

const INDENT: &str = "  ";
const POSTING_META_INDENT: &str = "    ";

/// Prints a file. Printing the result of parsing the output again gives the
/// same text.
pub fn format(file: &SyntaxFile) -> String {
    let column = currency_column(file);
    let mut out: String = file
        .items
        .iter()
        .map(|item| render_item(item, column))
        .collect::<Vec<_>>()
        .join("\n");
    if !out.is_empty() {
        out.push('\n');
    }
    out
}

fn postings(file: &SyntaxFile) -> impl Iterator<Item = &Posting> {
    file.items.iter().flat_map(|item| match &item.kind {
        ItemKind::Dated(d) => match &d.kind {
            DatedKind::Transaction(t) => t.postings.as_slice(),
            _ => &[],
        },
        _ => &[],
    })
}

/// The column where the currency of every posting starts.
fn currency_column(file: &SyntaxFile) -> usize {
    postings(file)
        .filter_map(|p| {
            let number = p.units.as_ref()?.number.as_ref()?;
            Some(width(&posting_prefix(p)) + 2 + width(&render_expr(number)))
        })
        .max()
        .unwrap_or(0)
}

fn width(text: &str) -> usize {
    text.chars().count()
}

fn render_item(item: &Item, column: usize) -> String {
    match &item.kind {
        ItemKind::Dated(dated) => render_dated(dated, column),
        ItemKind::Undated(undated, comment) => with_comment(render_undated(undated), comment),
        ItemKind::Blank => String::new(),
        ItemKind::Comment(text) | ItemKind::Ignored(text) | ItemKind::Invalid(text) => text.clone(),
    }
}

fn with_comment(line: String, comment: &Option<String>) -> String {
    match comment {
        Some(c) => format!("{line}  {c}"),
        None => line,
    }
}

fn render_undated(directive: &Undated) -> String {
    match directive {
        Undated::Option { name, value } => format!("option {} {}", quote(name), quote(value)),
        Undated::Plugin { name, config: None } => format!("plugin {}", quote(name)),
        Undated::Plugin {
            name,
            config: Some(config),
        } => format!("plugin {} {}", quote(name), quote(config)),
        Undated::Include { path } => format!("include {}", quote(path)),
        Undated::PushTag(tag) => format!("pushtag #{tag}"),
        Undated::PopTag(tag) => format!("poptag #{tag}"),
    }
}

fn render_dated(dated: &Dated, column: usize) -> String {
    let header = format!(
        "{} {}",
        dated.date.format("%Y-%m-%d"),
        render_header(&dated.kind)
    );
    let mut lines = vec![with_comment(header.trim_end().to_owned(), &dated.comment)];
    lines.extend(dated.meta.iter().flat_map(|m| render_meta(m, INDENT)));
    if let DatedKind::Transaction(txn) = &dated.kind {
        lines.extend(txn.postings.iter().flat_map(|p| render_posting(p, column)));
    }
    lines.extend(dated.tail_comments.iter().map(|c| format!("{INDENT}{c}")));
    lines.join("\n")
}

fn render_header(kind: &DatedKind) -> String {
    match kind {
        DatedKind::Open {
            account,
            currencies,
            booking,
        } => {
            let list: Vec<&str> = currencies.iter().map(|c| c.as_str()).collect();
            let booking = booking.map(|b| quote(b.name())).unwrap_or_default();
            join_words(&["open", account.as_str(), &list.join(","), &booking])
        }
        DatedKind::Close { account } => format!("close {account}"),
        DatedKind::Commodity { currency } => format!("commodity {currency}"),
        DatedKind::Balance {
            account,
            number,
            tolerance,
            currency,
        } => {
            let tolerance = tolerance.as_ref().map(|t| format!("~ {}", render_expr(t)));
            let tolerance = tolerance.unwrap_or_default();
            join_words(&[
                "balance",
                account.as_str(),
                &render_expr(number),
                &tolerance,
                currency.as_str(),
            ])
        }
        DatedKind::Pad { account, source } => format!("pad {account} {source}"),
        DatedKind::Note { account, text } => format!("note {account} {}", quote(text)),
        DatedKind::Document {
            account,
            path,
            tags,
            links,
        } => join_words(&[
            "document",
            account.as_str(),
            &quote(path),
            &tags_links(tags, links),
        ]),
        DatedKind::Price {
            currency,
            number,
            quote: q,
        } => format!("price {currency} {} {q}", render_expr(number)),
        DatedKind::Event { name, value } => format!("event {} {}", quote(name), quote(value)),
        DatedKind::Query { name, sql } => format!("query {} {}", quote(name), quote(sql)),
        DatedKind::Custom { name, values } => {
            let values: Vec<String> = values.iter().map(render_custom_value).collect();
            join_words(&["custom", &quote(name), &values.join(" ")])
        }
        DatedKind::Transaction(txn) => render_txn_header(txn),
    }
}

fn render_txn_header(txn: &Transaction) -> String {
    let flag = match txn.txn_keyword {
        true => "txn".to_owned(),
        false => txn.flag.to_string(),
    };
    let payee = txn.payee.as_deref().map(quote).unwrap_or_default();
    let narration = txn.narration.as_deref().map(quote).unwrap_or_default();
    join_words(&[
        &flag,
        &payee,
        &narration,
        &tags_links(&txn.tags, &txn.links),
    ])
}

fn tags_links(tags: &[Tag], links: &[Link]) -> String {
    let tags = tags.iter().map(|t| format!("#{t}"));
    let links = links.iter().map(|l| format!("^{l}"));
    tags.chain(links).collect::<Vec<_>>().join(" ")
}

/// Joins the non-empty words with single spaces.
fn join_words(words: &[&str]) -> String {
    let kept: Vec<&str> = words.iter().copied().filter(|w| !w.is_empty()).collect();
    kept.join(" ")
}

fn render_comments_before(comments: &Comments, indent: &str) -> Vec<String> {
    comments
        .before
        .iter()
        .map(|c| format!("{indent}{c}"))
        .collect()
}

fn render_meta(entry: &MetaEntry, indent: &str) -> Vec<String> {
    let mut lines = render_comments_before(&entry.comments, indent);
    let value = render_meta_value(&entry.value);
    let line = format!("{indent}{}: {value}", entry.key);
    lines.push(with_comment(
        line.trim_end().to_owned(),
        &entry.comments.trailing,
    ));
    lines
}

fn render_meta_value(value: &MetaValue) -> String {
    match value {
        MetaValue::Empty => String::new(),
        MetaValue::Currency(c) => c.to_string(),
        MetaValue::Tag(t) => format!("#{t}"),
        MetaValue::Link(l) => format!("^{l}"),
        MetaValue::String(s) => quote(s),
        MetaValue::Account(a) => a.to_string(),
        MetaValue::Date(d) => d.format("%Y-%m-%d").to_string(),
        MetaValue::Bool(b) => bool_word(*b).to_owned(),
        MetaValue::Number(n) => render_expr(n),
        MetaValue::Amount(n, c) => format!("{} {c}", render_expr(n)),
    }
}

fn render_custom_value(value: &CustomValue) -> String {
    render_meta_value(&MetaValue::from(value.clone()))
}

fn bool_word(b: bool) -> &'static str {
    if b {
        "TRUE"
    } else {
        "FALSE"
    }
}

fn posting_prefix(posting: &Posting) -> String {
    let flag = posting.flag.map(|f| format!("{f} ")).unwrap_or_default();
    format!("{INDENT}{flag}{}", posting.account)
}

fn render_posting(posting: &Posting, column: usize) -> Vec<String> {
    let mut lines = render_comments_before(&posting.comments, INDENT);
    let prefix = posting_prefix(posting);
    let units = posting
        .units
        .as_ref()
        .map(|u| aligned_units(&prefix, u, column));
    let cost = posting.cost.as_ref().map(render_cost);
    let price = posting.price.as_ref().map(render_price);
    let tail = [units, cost, price]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" ");
    let line = format!("{prefix}{tail}");
    lines.push(with_comment(line, &posting.comments.trailing));
    lines.extend(
        posting
            .meta
            .iter()
            .flat_map(|m| render_meta(m, POSTING_META_INDENT)),
    );
    lines
}

/// The units with leading spaces so that the currency starts at `column`.
fn aligned_units(prefix: &str, units: &AmountSpec, column: usize) -> String {
    let text = render_amount(units);
    let number_width = units.number.as_ref().map_or(0, |n| width(&render_expr(n)));
    let pad = column.saturating_sub(width(prefix) + number_width).max(2);
    format!("{}{text}", " ".repeat(pad))
}

fn render_amount(amount: &AmountSpec) -> String {
    let number = amount.number.as_ref().map(render_expr).unwrap_or_default();
    let currency = amount
        .currency
        .as_ref()
        .map(|c| c.as_str())
        .unwrap_or_default();
    join_words(&[&number, currency])
}

fn render_cost(cost: &CostSpec) -> String {
    let (open, close) = match cost.total_braces {
        true => ("{{", "}}"),
        false => ("{", "}"),
    };
    let number = cost.number.as_ref().map(render_expr).unwrap_or_default();
    let total = cost
        .number_total
        .as_ref()
        .map(|t| format!("# {}", render_expr(t)));
    let currency = cost
        .currency
        .as_ref()
        .map(|c| c.as_str())
        .unwrap_or_default();
    let amount = join_words(&[&number, &total.unwrap_or_default(), currency]);
    let date = cost
        .date
        .map(|d| d.format("%Y-%m-%d").to_string())
        .unwrap_or_default();
    let label = cost.label.as_deref().map(quote).unwrap_or_default();
    let merge = if cost.merge { "*" } else { "" };
    let parts: Vec<&str> = [amount.as_str(), &date, &label, merge]
        .into_iter()
        .filter(|p| !p.is_empty())
        .collect();
    format!("{open}{}{close}", parts.join(", "))
}

fn render_price(price: &PriceSpec) -> String {
    let at = if price.total { "@@" } else { "@" };
    join_words(&[at, &render_amount(&price.amount)])
}

/// Prints an expression; binary operators get a space on each side.
pub fn render_expr(expr: &Expr) -> String {
    match expr {
        Expr::Number(n) => n.to_string(),
        Expr::Neg(e) => format!("-{}", render_expr(e)),
        Expr::Pos(e) => format!("+{}", render_expr(e)),
        Expr::Group(e) => format!("({})", render_expr(e)),
        Expr::Binary(a, op, b) => format!("{} {} {}", render_expr(a), op.symbol(), render_expr(b)),
    }
}

/// Puts a string in double quotes, escaping `"` and `\`.
fn quote(text: &str) -> String {
    let escaped = text.replace('\\', "\\\\").replace('"', "\\\"");
    format!("\"{escaped}\"")
}
