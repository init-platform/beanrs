//! From syntax trees to directives: numbers computed, tags pushed, names checked.
//!
//! Transactions come out as [`Draft`]s: their postings may still miss numbers,
//! currencies and lots. Booking completes them.

use rust_decimal::Decimal;

use super::amount::Amount;
use super::diagnostic::{Code, Diagnostic, FileId, Location};
use super::directive::{CustomValue, Directive, Kind, Meta, MetaValue};
use super::options::Options;
use crate::syntax::{
    self, Account, Currency, Date, Dated, DatedKind, Expr, Flag, ItemKind, Link, Span, SyntaxFile,
    Tag, Undated,
};

/// A parsed file with its display name.
#[derive(Debug, Clone)]
pub struct SourceFile {
    /// Name shown in messages, usually the path.
    pub name: String,
    /// The parsed text.
    pub syntax: SyntaxFile,
}

/// A cost as written, numbers computed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CostDraft {
    /// Cost per unit.
    pub per_unit: Option<Decimal>,
    /// Total cost (from `{{...}}` or after `#`).
    pub total: Option<Decimal>,
    /// Cost currency.
    pub currency: Option<Currency>,
    /// Lot date.
    pub date: Option<Date>,
    /// Lot label.
    pub label: Option<String>,
    /// `*`: merge lots.
    pub merge: bool,
}

/// A price as written, number computed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriceDraft {
    /// Written with `@@`.
    pub total: bool,
    /// The number, if written.
    pub number: Option<Decimal>,
    /// The currency, if written.
    pub currency: Option<Currency>,
}

/// A posting before booking.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftPosting {
    /// The account.
    pub account: Account,
    /// Posting flag.
    pub flag: Option<Flag>,
    /// Units number, if written.
    pub number: Option<Decimal>,
    /// Units currency, if written.
    pub currency: Option<Currency>,
    /// The cost, if written.
    pub cost: Option<CostDraft>,
    /// The price, if written.
    pub price: Option<PriceDraft>,
    /// Metadata.
    pub meta: Meta,
    /// Where it was written.
    pub location: Location,
}

/// A transaction before booking.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Draft {
    /// The date.
    pub date: Date,
    /// The flag.
    pub flag: Flag,
    /// Payee.
    pub payee: Option<String>,
    /// Narration.
    pub narration: Option<String>,
    /// Tags, with those of the tag stack.
    pub tags: Vec<Tag>,
    /// Links.
    pub links: Vec<Link>,
    /// Postings.
    pub postings: Vec<DraftPosting>,
    /// Metadata.
    pub meta: Meta,
    /// Where it was written.
    pub location: Location,
}

/// A lowered entry: complete, or a transaction still to book.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    /// A complete directive.
    Ready(Directive),
    /// A transaction to book.
    Draft(Draft),
}

impl Entry {
    /// The date.
    pub fn date(&self) -> Date {
        match self {
            Entry::Ready(d) => d.date,
            Entry::Draft(d) => d.date,
        }
    }

    /// Rank among entries of the same date.
    pub fn day_rank(&self) -> u8 {
        match self {
            Entry::Ready(d) => d.kind.day_rank(),
            Entry::Draft(_) => 4,
        }
    }

    /// Where it was written.
    pub fn location(&self) -> Location {
        match self {
            Entry::Ready(d) => d.location,
            Entry::Draft(d) => d.location,
        }
    }
}

/// Lowers every file, in the order given.
pub fn lower(files: &[SourceFile], options: &Options) -> (Vec<Entry>, Vec<Diagnostic>) {
    let mut entries = Vec::new();
    let mut problems = Vec::new();
    for (index, file) in files.iter().enumerate() {
        let mut lowering = Lowering {
            file: FileId(index),
            options,
            tags: Vec::new(),
            problems: Vec::new(),
        };
        entries.extend(lowering.file(&file.syntax));
        problems.append(&mut lowering.problems);
    }
    (entries, problems)
}

struct Lowering<'a> {
    file: FileId,
    options: &'a Options,
    tags: Vec<(Tag, Span)>,
    problems: Vec<Diagnostic>,
}

/// A failure that drops the directive being lowered.
type Dropped = (Code, String, Span);

impl Lowering<'_> {
    fn at(&self, span: Span) -> Location {
        Location {
            file: self.file,
            span,
        }
    }

    fn file(&mut self, file: &SyntaxFile) -> Vec<Entry> {
        let mut out = Vec::new();
        for item in &file.items {
            match &item.kind {
                ItemKind::Dated(d) => out.extend(self.dated(d, item.span)),
                ItemKind::Undated(u, _) => self.tag_stack(u, item.span),
                _ => {}
            }
        }
        for (tag, span) in std::mem::take(&mut self.tags) {
            let message = format!("pushtag #{tag} has no matching poptag");
            self.problems.push(Diagnostic::new(
                Code::UnbalancedTagStack,
                message,
                self.at(span),
            ));
        }
        out
    }

    fn tag_stack(&mut self, directive: &Undated, span: Span) {
        match directive {
            Undated::PushTag(tag) => self.tags.push((tag.clone(), span)),
            Undated::PopTag(tag) => self.pop_tag(tag, span),
            _ => {}
        }
    }

    fn pop_tag(&mut self, tag: &Tag, span: Span) {
        match self.tags.iter().rposition(|(t, _)| t == tag) {
            Some(index) => {
                self.tags.remove(index);
            }
            None => {
                let message = format!("poptag #{tag} without a matching pushtag");
                self.problems.push(Diagnostic::new(
                    Code::UnbalancedTagStack,
                    message,
                    self.at(span),
                ));
            }
        }
    }

    fn dated(&mut self, dated: &Dated, span: Span) -> Option<Entry> {
        let result = self
            .check_roots(dated, span)
            .and_then(|_| self.entry(dated, span));
        match result {
            Ok(entry) => Some(entry),
            Err((code, message, span)) => {
                self.problems
                    .push(Diagnostic::new(code, message, self.at(span)));
                None
            }
        }
    }

    fn check_roots(&self, dated: &Dated, span: Span) -> Result<(), Dropped> {
        let bad = accounts_of(dated)
            .into_iter()
            .find(|a| !self.options.has_valid_root(a));
        match bad {
            None => Ok(()),
            Some(account) => {
                let roots = self.options.root_names.join(", ");
                let message = format!("account {account} must start with one of: {roots}");
                Err((Code::InvalidAccountRoot, message, span))
            }
        }
    }

    fn entry(&self, dated: &Dated, span: Span) -> Result<Entry, Dropped> {
        let meta = meta(&dated.meta).map_err(|e| with_span(e, span))?;
        let location = self.at(span);
        let entry = match &dated.kind {
            DatedKind::Transaction(t) => Entry::Draft(self.draft(dated.date, t, meta, location)?),
            kind => Entry::Ready(Directive {
                date: dated.date,
                kind: ready_kind(kind).map_err(|e| with_span(e, span))?,
                meta,
                location,
            }),
        };
        Ok(entry)
    }

    fn draft(
        &self,
        date: Date,
        t: &syntax::Transaction,
        meta: Meta,
        location: Location,
    ) -> Result<Draft, Dropped> {
        let postings = t
            .postings
            .iter()
            .map(|p| self.posting(p))
            .collect::<Result<Vec<_>, _>>()?;
        let mut tags = t.tags.clone();
        for (tag, _) in &self.tags {
            if !tags.contains(tag) {
                tags.push(tag.clone());
            }
        }
        Ok(Draft {
            date,
            flag: t.flag,
            payee: t.payee.clone(),
            narration: t.narration.clone(),
            tags,
            links: t.links.clone(),
            postings,
            meta,
            location,
        })
    }

    fn posting(&self, p: &syntax::Posting) -> Result<DraftPosting, Dropped> {
        let units = p.units.clone().unwrap_or_default();
        let cost = p.cost.as_ref().map(cost_draft).transpose();
        let price = p.price.as_ref().map(price_draft).transpose();
        let fix = |e: (Code, String)| with_span(e, p.span);
        Ok(DraftPosting {
            account: p.account.clone(),
            flag: p.flag,
            number: optional_number(&units.number).map_err(fix)?,
            currency: units.currency.clone(),
            cost: cost.map_err(fix)?,
            price: price.map_err(fix)?,
            meta: meta(&p.meta).map_err(fix)?,
            location: self.at(p.span),
        })
    }
}

fn with_span((code, message): (Code, String), span: Span) -> Dropped {
    (code, message, span)
}

type Lowered<T> = Result<T, (Code, String)>;

/// Every account a dated directive names.
fn accounts_of(dated: &Dated) -> Vec<&Account> {
    match &dated.kind {
        DatedKind::Open { account, .. }
        | DatedKind::Close { account }
        | DatedKind::Balance { account, .. }
        | DatedKind::Note { account, .. }
        | DatedKind::Document { account, .. } => vec![account],
        DatedKind::Pad { account, source } => vec![account, source],
        DatedKind::Transaction(t) => t.postings.iter().map(|p| &p.account).collect(),
        _ => Vec::new(),
    }
}

fn number(expr: &Expr) -> Lowered<Decimal> {
    expr.evaluate().ok_or_else(|| {
        let text = syntax::render_expr(expr);
        (Code::InvalidNumber, format!("cannot compute {text}"))
    })
}

fn optional_number(expr: &Option<Expr>) -> Lowered<Option<Decimal>> {
    expr.as_ref().map(number).transpose()
}

fn unsigned(value: Option<Decimal>, what: &str) -> Lowered<Option<Decimal>> {
    match value {
        Some(n) if n.is_sign_negative() && !n.is_zero() => Err((
            Code::NegativeCost,
            format!("{what} must not be negative: {n}"),
        )),
        other => Ok(other),
    }
}

fn cost_draft(spec: &syntax::CostSpec) -> Lowered<CostDraft> {
    let first = unsigned(optional_number(&spec.number)?, "a cost")?;
    let second = unsigned(optional_number(&spec.number_total)?, "a cost")?;
    let (per_unit, total) = match spec.total_braces {
        true => (None, first),
        false => (first, second),
    };
    Ok(CostDraft {
        per_unit,
        total,
        currency: spec.currency.clone(),
        date: spec.date,
        label: spec.label.clone(),
        merge: spec.merge,
    })
}

fn price_draft(spec: &syntax::PriceSpec) -> Lowered<PriceDraft> {
    Ok(PriceDraft {
        total: spec.total,
        number: unsigned(optional_number(&spec.amount.number)?, "a price")?,
        currency: spec.amount.currency.clone(),
    })
}

fn meta(entries: &[syntax::MetaEntry]) -> Lowered<Meta> {
    entries
        .iter()
        .map(|e| Ok((e.key.clone(), meta_value(&e.value)?)))
        .collect::<Lowered<Vec<_>>>()
        .map(Meta)
}

fn meta_value(value: &syntax::MetaValue) -> Lowered<MetaValue> {
    use syntax::MetaValue as S;
    Ok(match value {
        S::Empty => MetaValue::Empty,
        S::String(s) => MetaValue::String(s.clone()),
        S::Account(a) => MetaValue::Account(a.clone()),
        S::Currency(c) => MetaValue::Currency(c.clone()),
        S::Date(d) => MetaValue::Date(*d),
        S::Tag(t) => MetaValue::Tag(t.clone()),
        S::Link(l) => MetaValue::Link(l.clone()),
        S::Bool(b) => MetaValue::Bool(*b),
        S::Number(n) => MetaValue::Number(number(n)?),
        S::Amount(n, c) => MetaValue::Amount(Amount::new(number(n)?, c.clone())),
    })
}

fn custom_value(value: &syntax::CustomValue) -> Lowered<CustomValue> {
    use syntax::CustomValue as S;
    Ok(match value {
        S::String(s) => CustomValue::String(s.clone()),
        S::Date(d) => CustomValue::Date(*d),
        S::Bool(b) => CustomValue::Bool(*b),
        S::Account(a) => CustomValue::Account(a.clone()),
        S::Number(n) => CustomValue::Number(number(n)?),
        S::Amount(n, c) => CustomValue::Amount(Amount::new(number(n)?, c.clone())),
    })
}

fn ready_kind(kind: &DatedKind) -> Lowered<Kind> {
    Ok(match kind {
        DatedKind::Open {
            account,
            currencies,
            booking,
        } => Kind::Open {
            account: account.clone(),
            currencies: currencies.clone(),
            booking: *booking,
        },
        DatedKind::Close { account } => Kind::Close {
            account: account.clone(),
        },
        DatedKind::Commodity { currency } => Kind::Commodity {
            currency: currency.clone(),
        },
        DatedKind::Balance {
            account,
            number: n,
            tolerance,
            currency,
        } => Kind::Balance {
            account: account.clone(),
            amount: Amount::new(number(n)?, currency.clone()),
            tolerance: optional_number(tolerance)?,
        },
        DatedKind::Price {
            currency,
            number: n,
            quote,
        } => Kind::Price {
            currency: currency.clone(),
            amount: Amount::new(number(n)?, quote.clone()),
        },
        DatedKind::Custom { name, values } => Kind::Custom {
            name: name.clone(),
            values: values.iter().map(custom_value).collect::<Lowered<_>>()?,
        },
        other => plain_kind(other),
    })
}

/// Kinds without numbers.
fn plain_kind(kind: &DatedKind) -> Kind {
    match kind {
        DatedKind::Pad { account, source } => Kind::Pad {
            account: account.clone(),
            source: source.clone(),
        },
        DatedKind::Note { account, text } => Kind::Note {
            account: account.clone(),
            text: text.clone(),
        },
        DatedKind::Document {
            account,
            path,
            tags,
            links,
        } => Kind::Document {
            account: account.clone(),
            path: path.clone(),
            tags: tags.clone(),
            links: links.clone(),
        },
        DatedKind::Event { name, value } => Kind::Event {
            name: name.clone(),
            value: value.clone(),
        },
        DatedKind::Query { name, sql } => Kind::Query {
            name: name.clone(),
            sql: sql.clone(),
        },
        _ => unreachable!("kinds with numbers are handled by ready_kind"),
    }
}
