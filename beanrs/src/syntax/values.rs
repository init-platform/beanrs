//! Values of metadata entries and of `custom` directives.

use super::ast::{CustomValue, MetaValue};
use super::diagnostic::Code;
use super::scanner::{fail, Scanner, Step};
use super::tokens::{
    account, at_account, at_currency, at_date, at_expr, currency, date, expr, link, peek_word,
    string, tag, word,
};

/// Reads the value after `key:`; an empty value is allowed.
pub(crate) fn meta_value(sc: &mut Scanner) -> Step<MetaValue> {
    match sc.peek() {
        _ if sc.at_line_end() => Ok(MetaValue::Empty),
        Some('#') => tag(sc).map(MetaValue::Tag),
        Some('^') => link(sc).map(MetaValue::Link),
        _ if at_currency(sc) && !is_bool(sc) => currency(sc).map(MetaValue::Currency),
        _ => common(sc).map(Into::into),
    }
}

/// Reads the values of a `custom` directive up to the end of the line.
pub(crate) fn custom_values(sc: &mut Scanner) -> Step<Vec<CustomValue>> {
    let mut values = Vec::new();
    loop {
        sc.skip_blanks();
        if sc.at_line_end() {
            return Ok(values);
        }
        values.push(common(sc)?);
    }
}

fn is_bool(sc: &Scanner) -> bool {
    matches!(peek_word(sc), "TRUE" | "FALSE")
}

/// Values allowed both in metadata and in `custom`.
fn common(sc: &mut Scanner) -> Step<CustomValue> {
    match sc.peek() {
        Some('"') => string(sc).map(CustomValue::String),
        _ if at_date(sc) => date(sc).map(CustomValue::Date),
        _ if is_bool(sc) => Ok(CustomValue::Bool(word(sc) == "TRUE")),
        _ if at_account(sc) => account(sc).map(CustomValue::Account),
        _ if at_expr(sc) => number_or_amount(sc),
        _ => fail(Code::UnexpectedToken, "expected a value", sc.here()),
    }
}

fn number_or_amount(sc: &mut Scanner) -> Step<CustomValue> {
    let number = expr(sc)?;
    let save = sc.pos();
    sc.skip_blanks();
    if at_currency(sc) && !is_bool(sc) {
        return Ok(CustomValue::Amount(number, currency(sc)?));
    }
    sc.set_pos(save);
    Ok(CustomValue::Number(number))
}

impl From<CustomValue> for MetaValue {
    fn from(value: CustomValue) -> Self {
        match value {
            CustomValue::String(s) => MetaValue::String(s),
            CustomValue::Date(d) => MetaValue::Date(d),
            CustomValue::Bool(b) => MetaValue::Bool(b),
            CustomValue::Account(a) => MetaValue::Account(a),
            CustomValue::Number(n) => MetaValue::Number(n),
            CustomValue::Amount(n, c) => MetaValue::Amount(n, c),
        }
    }
}
