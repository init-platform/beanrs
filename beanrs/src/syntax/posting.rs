//! Posting lines: flag, account, units, cost and price.

use super::ast::{AmountSpec, Comments, CostSpec, Posting, PriceSpec};
use super::diagnostic::Code;
use super::directive::flag_at;
use super::scanner::{fail, Scanner, Step};
use super::tokens::{account, at_currency, at_date, at_expr, currency, date, expr, string};

/// Reads one posting line; the cursor is after the indentation.
pub(crate) fn posting(sc: &mut Scanner, before: Vec<String>) -> Step<Posting> {
    let start = sc.pos();
    let flag = flag_at(sc);
    if flag.is_some() {
        sc.bump();
        sc.skip_blanks();
    }
    let account = account(sc)?;
    sc.skip_blanks();
    let units = amount_spec(sc)?;
    sc.skip_blanks();
    let cost = optional(sc, '{', cost_spec)?;
    sc.skip_blanks();
    let price = optional(sc, '@', price_spec)?;
    let span = sc.span_from(start);
    let trailing = sc.finish_line()?;
    Ok(Posting {
        flag,
        account,
        units,
        cost,
        price,
        meta: Vec::new(),
        comments: Comments { before, trailing },
        span,
    })
}

fn optional<T>(sc: &mut Scanner, open: char, read: fn(&mut Scanner) -> Step<T>) -> Step<Option<T>> {
    match sc.peek() == Some(open) {
        true => read(sc).map(Some),
        false => Ok(None),
    }
}

/// A number and/or a currency; `None` when neither is written.
fn amount_spec(sc: &mut Scanner) -> Step<Option<AmountSpec>> {
    let number = match at_expr(sc) {
        true => Some(expr(sc)?),
        false => None,
    };
    let save = sc.pos();
    sc.skip_blanks();
    let currency = match at_currency(sc) {
        true => Some(currency(sc)?),
        false => {
            sc.set_pos(save);
            None
        }
    };
    let written = number.is_some() || currency.is_some();
    Ok(written.then_some(AmountSpec { number, currency }))
}

fn price_spec(sc: &mut Scanner) -> Step<PriceSpec> {
    sc.eat('@');
    let total = sc.eat('@');
    sc.skip_blanks();
    let amount = amount_spec(sc)?.unwrap_or_default();
    Ok(PriceSpec { total, amount })
}

fn cost_spec(sc: &mut Scanner) -> Step<CostSpec> {
    sc.eat('{');
    let mut spec = CostSpec {
        total_braces: sc.eat('{'),
        ..CostSpec::default()
    };
    sc.skip_blanks();
    if close_cost(sc, spec.total_braces) {
        return Ok(spec);
    }
    loop {
        cost_component(sc, &mut spec)?;
        sc.skip_blanks();
        if close_cost(sc, spec.total_braces) {
            return Ok(spec);
        }
        if !sc.eat(',') {
            return fail(
                Code::UnexpectedToken,
                "expected `,` or the end of the cost",
                sc.here(),
            );
        }
        sc.skip_blanks();
    }
}

fn close_cost(sc: &mut Scanner, double: bool) -> bool {
    let closing = if double { "}}" } else { "}" };
    let hit = sc.rest().starts_with(closing);
    if hit {
        sc.set_pos(sc.pos() + closing.len());
    }
    hit
}

fn cost_component(sc: &mut Scanner, spec: &mut CostSpec) -> Step<()> {
    match sc.peek() {
        Some('*') => {
            sc.bump();
            spec.merge = true;
        }
        Some('"') => spec.label = Some(string(sc)?),
        _ if at_date(sc) => spec.date = Some(date(sc)?),
        Some('#') => cost_total_part(sc, spec)?,
        _ if at_expr(sc) => cost_amount(sc, spec)?,
        _ if at_currency(sc) => spec.currency = Some(currency(sc)?),
        _ => {
            return fail(
                Code::UnexpectedToken,
                "unexpected text in the cost",
                sc.here(),
            )
        }
    }
    Ok(())
}

/// `number [# number] [currency]`
fn cost_amount(sc: &mut Scanner, spec: &mut CostSpec) -> Step<()> {
    spec.number = Some(expr(sc)?);
    sc.skip_blanks();
    if sc.peek() == Some('#') {
        return cost_total_part(sc, spec);
    }
    cost_currency(sc, spec)
}

/// `# [number] [currency]`
fn cost_total_part(sc: &mut Scanner, spec: &mut CostSpec) -> Step<()> {
    sc.bump();
    sc.skip_blanks();
    if at_expr(sc) {
        spec.number_total = Some(expr(sc)?);
        sc.skip_blanks();
    }
    cost_currency(sc, spec)
}

fn cost_currency(sc: &mut Scanner, spec: &mut CostSpec) -> Step<()> {
    if at_currency(sc) {
        spec.currency = Some(currency(sc)?);
    }
    Ok(())
}
