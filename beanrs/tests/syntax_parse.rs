//! Parsing rules from the Beancount language syntax documentation.

// Complexity limits are for library code; tests list many cases in a row.
#![allow(clippy::cognitive_complexity)]

use beanrs::syntax::{
    parse, render_expr, Booking, Code, CustomValue, Dated, DatedKind, ItemKind, MetaValue,
    Transaction, Undated,
};
use rust_decimal::Decimal;

fn dec(text: &str) -> Decimal {
    text.parse().unwrap()
}

fn only_dated(src: &str) -> Dated {
    let file = parse(src);
    assert_eq!(
        file.diagnostics,
        vec![],
        "unexpected diagnostics for {src:?}"
    );
    let mut all: Vec<Dated> = file.dated().cloned().collect();
    assert_eq!(all.len(), 1, "expected one dated directive in {src:?}");
    all.remove(0)
}

fn only_txn(src: &str) -> Transaction {
    match only_dated(src).kind {
        DatedKind::Transaction(t) => t,
        other => panic!("expected a transaction, got {other:?}"),
    }
}

fn codes(src: &str) -> Vec<Code> {
    parse(src).diagnostics.iter().map(|d| d.code).collect()
}

#[test]
fn reads_dates_with_dashes_and_with_slashes() {
    let a = only_dated("2014-02-03 open Assets:US:BofA:Checking\n");
    let b = only_dated("2014/02/03 open Assets:US:BofA:Checking\n");
    assert_eq!(a.date, b.date);
    assert_eq!(a.date.to_string(), "2014-02-03");
}

#[test]
fn rejects_a_date_that_does_not_exist() {
    assert_eq!(
        codes("2014-02-30 open Assets:Cash\n"),
        vec![Code::InvalidDate]
    );
}

#[test]
fn reads_open_with_currencies_and_booking_method() {
    let d = only_dated("2014-05-01 open Liabilities:CreditCard:CapitalOne USD, CAD \"FIFO\"\n");
    let DatedKind::Open {
        account,
        currencies,
        booking,
    } = d.kind
    else {
        panic!()
    };
    assert_eq!(account.as_str(), "Liabilities:CreditCard:CapitalOne");
    let names: Vec<&str> = currencies.iter().map(|c| c.as_str()).collect();
    assert_eq!(names, ["USD", "CAD"]);
    assert_eq!(booking, Some(Booking::Fifo));
}

#[test]
fn reads_open_without_constraints() {
    let d = only_dated("1990-01-01 open Expenses:Restaurant\n");
    let DatedKind::Open {
        currencies,
        booking,
        ..
    } = d.kind
    else {
        panic!()
    };
    assert!(currencies.is_empty());
    assert_eq!(booking, None);
}

#[test]
fn reports_an_unknown_booking_method() {
    assert_eq!(
        codes("2014-01-01 open Assets:Invest \"RANDOM\"\n"),
        vec![Code::UnknownBooking]
    );
}

#[test]
fn knows_every_documented_booking_method() {
    for name in ["STRICT", "NONE", "FIFO", "LIFO", "AVERAGE"] {
        let d = only_dated(&format!("2014-01-01 open Assets:Invest \"{name}\"\n"));
        let DatedKind::Open {
            booking: Some(b), ..
        } = d.kind
        else {
            panic!()
        };
        assert_eq!(b.name(), name);
    }
}

#[test]
fn reads_close_and_commodity() {
    let close = only_dated("2016-11-28 close Liabilities:CreditCard:CapitalOne\n");
    assert!(matches!(close.kind, DatedKind::Close { .. }));
    let commodity = only_dated("1867-07-01 commodity CAD\n  name: \"Canadian Dollar\"\n");
    let DatedKind::Commodity { currency } = commodity.kind else {
        panic!()
    };
    assert_eq!(currency.as_str(), "CAD");
    assert_eq!(
        commodity.meta[0].value,
        MetaValue::String("Canadian Dollar".into())
    );
}

#[test]
fn reads_a_transaction_with_payee_and_narration() {
    let t = only_txn(
        "2014-05-05 * \"Cafe Mogador\" \"Lamb tagine with wine\"\n  Liabilities:CreditCard:CapitalOne -37.45 USD\n  Expenses:Restaurant\n",
    );
    assert_eq!(t.flag.as_char(), '*');
    assert_eq!(t.payee.as_deref(), Some("Cafe Mogador"));
    assert_eq!(t.narration.as_deref(), Some("Lamb tagine with wine"));
    assert_eq!(t.postings.len(), 2);
    let units = t.postings[0].units.as_ref().unwrap();
    assert_eq!(
        units.number.as_ref().unwrap().evaluate(),
        Some(dec("-37.45"))
    );
    assert_eq!(units.currency.as_ref().unwrap().as_str(), "USD");
    assert!(t.postings[1].units.is_none());
}

#[test]
fn a_single_string_is_the_narration() {
    let t =
        only_txn("2014-05-05 * \"Lamb tagine with wine\"\n  Assets:Cash -1 USD\n  Expenses:Food\n");
    assert_eq!(t.payee, None);
    assert_eq!(t.narration.as_deref(), Some("Lamb tagine with wine"));
}

#[test]
fn a_transaction_may_have_no_strings() {
    let t = only_txn("2014-05-05 *\n  Assets:Cash -1 USD\n  Expenses:Food\n");
    assert_eq!((t.payee, t.narration), (None, None));
}

#[test]
fn rejects_three_strings_on_a_transaction() {
    assert_eq!(
        codes("2014-05-05 * \"a\" \"b\" \"c\"\n"),
        vec![Code::UnexpectedToken]
    );
}

#[test]
fn the_txn_keyword_gives_the_default_flag() {
    let t = only_txn("2014-05-05 txn \"Cafe\" \"Tagine\"\n  Assets:Cash -1 USD\n  Expenses:Food\n");
    assert_eq!(t.flag.as_char(), '*');
    assert!(t.txn_keyword);
}

#[test]
fn reads_flags_on_postings() {
    let t = only_txn(
        "2014-05-05 ! \"Transfer from Savings account\"\n  Assets:MyBank:Checking -400.00 USD\n  ! Assets:MyBank:Savings\n",
    );
    assert_eq!(t.flag.as_char(), '!');
    assert_eq!(t.postings[0].flag, None);
    assert_eq!(t.postings[1].flag.map(|f| f.as_char()), Some('!'));
}

#[test]
fn evaluates_arithmetic_in_amounts() {
    let t = only_txn(
        "2014-10-05 * \"Costco\"\n  Liabilities:CreditCard -45.00 USD\n  Assets:John ((40.00/3) + 5) USD\n  Assets:Michael 40.00/3 USD\n  Expenses:Shopping\n",
    );
    let value = |i: usize| {
        t.postings[i]
            .units
            .as_ref()
            .unwrap()
            .number
            .as_ref()
            .unwrap()
            .evaluate()
            .unwrap()
    };
    assert_eq!(value(1).round_dp(2), dec("18.33"));
    assert_eq!(value(2).round_dp(2), dec("13.33"));
}

#[test]
fn multiplication_binds_tighter_than_addition() {
    let t = only_txn("2014-10-05 *\n  Assets:A 1 + 2 * 3 USD\n  Assets:B -(7) USD\n");
    let a = t.postings[0]
        .units
        .as_ref()
        .unwrap()
        .number
        .clone()
        .unwrap();
    let b = t.postings[1]
        .units
        .as_ref()
        .unwrap()
        .number
        .clone()
        .unwrap();
    assert_eq!(a.evaluate(), Some(dec("7")));
    assert_eq!(b.evaluate(), Some(dec("-7")));
    assert_eq!(render_expr(&a), "1 + 2 * 3");
}

#[test]
fn division_by_zero_has_no_value() {
    let t = only_txn("2014-10-05 *\n  Assets:A 1/0 USD\n  Assets:B\n");
    let a = t.postings[0]
        .units
        .as_ref()
        .unwrap()
        .number
        .clone()
        .unwrap();
    assert_eq!(a.evaluate(), None);
}

#[test]
fn keeps_the_written_scale_of_numbers() {
    let t = only_txn("2014-10-05 *\n  Assets:A 10.00 USD\n  Assets:B\n");
    let n = t.postings[0]
        .units
        .as_ref()
        .unwrap()
        .number
        .as_ref()
        .unwrap();
    assert_eq!(render_expr(n), "10.00");
}

#[test]
fn reads_prices_per_unit_and_total() {
    let t = only_txn(
        "2012-11-03 *\n  Assets:MyBank:Checking -400.00 USD @ 1.09 CAD\n  Assets:SocGen 436.01 CAD\n  Assets:X -400.00 USD @@ 436.01 CAD\n",
    );
    let unit = t.postings[0].price.as_ref().unwrap();
    assert!(!unit.total);
    assert_eq!(unit.amount.currency.as_ref().unwrap().as_str(), "CAD");
    assert!(t.postings[2].price.as_ref().unwrap().total);
}

#[test]
fn reads_a_number_without_a_currency() {
    let t = only_txn(
        "2014-02-09 *\n  Assets:OANDA:USDollar 40000.00\n  Assets:Checking -40000.00 USD\n",
    );
    let units = t.postings[0].units.as_ref().unwrap();
    assert!(units.number.is_some());
    assert!(units.currency.is_none());
}

#[test]
fn reads_every_form_of_cost() {
    let t = only_txn(concat!(
        "2014-02-11 *\n",
        "  Assets:A 10 GOOG {502.12 USD}\n",
        "  Assets:A 10 GOOG {{5021.20 USD}}\n",
        "  Assets:A 10 GOOG {502.12 # 9.95 USD}\n",
        "  Assets:A 10 GOOG {502.12 USD, 2014-05-12}\n",
        "  Assets:A 20 IVV {183.07 USD, \"ref-001\"}\n",
        "  Assets:A -12 HOOL {2015-04-01}\n",
        "  Assets:A -12 HOOL {}\n",
        "  Assets:A -12 HOOL {*}\n",
        "  Assets:A 35 HOOL {2015-04-25, 27.00 USD, \"hooli-123\"}\n",
        "  Assets:A 1 HOOL {# 9.95 USD}\n",
    ));
    let cost = |i: usize| t.postings[i].cost.clone().unwrap();
    assert_eq!(cost(0).number.unwrap().evaluate(), Some(dec("502.12")));
    assert!(cost(1).total_braces);
    assert_eq!(cost(2).number_total.unwrap().evaluate(), Some(dec("9.95")));
    assert_eq!(cost(3).date.unwrap().to_string(), "2014-05-12");
    assert_eq!(cost(4).label.as_deref(), Some("ref-001"));
    assert!(cost(5).number.is_none() && cost(5).date.is_some());
    assert_eq!(cost(6), Default::default());
    assert!(cost(7).merge);
    let full = cost(8);
    assert!(full.date.is_some() && full.label.is_some() && full.currency.is_some());
    assert!(cost(9).number.is_none() && cost(9).number_total.is_some());
}

#[test]
fn reads_cost_and_price_together() {
    let t = only_txn(
        "2014-07-11 *\n  Assets:ETrade:IVV -10 IVV {183.07 USD} @ 197.90 USD\n  Assets:Cash\n",
    );
    let p = &t.postings[0];
    assert!(p.cost.is_some() && p.price.is_some());
}

#[test]
fn rejects_garbage_inside_a_cost() {
    assert_eq!(
        codes("2014-07-11 *\n  Assets:A 1 X {183.07 USD ?}\n"),
        vec![Code::UnexpectedToken]
    );
    assert_eq!(
        codes("2014-07-11 *\n  Assets:A 1 X {@}\n"),
        vec![Code::UnexpectedToken]
    );
}

#[test]
fn reads_tags_and_links() {
    let t = only_txn("2014-04-23 * \"Flight\" #berlin-trip-2014 #germany ^invoice-17\n  Expenses:Flights 1 USD\n  Assets:Cash\n");
    let tags: Vec<&str> = t.tags.iter().map(|t| t.as_str()).collect();
    assert_eq!(tags, ["berlin-trip-2014", "germany"]);
    assert_eq!(t.links[0].as_str(), "invoice-17");
}

#[test]
fn reads_balance_with_and_without_tolerance() {
    let a = only_dated("2014-12-26 balance Liabilities:US:CreditCard -3492.02 USD\n");
    let DatedKind::Balance {
        number, tolerance, ..
    } = a.kind
    else {
        panic!()
    };
    assert_eq!(number.evaluate(), Some(dec("-3492.02")));
    assert!(tolerance.is_none());
    let b = only_dated("2013-09-20 balance Assets:Investing:Funds 319.020 ~ 0.002 RGAGX\n");
    let DatedKind::Balance {
        tolerance,
        currency,
        ..
    } = b.kind
    else {
        panic!()
    };
    assert_eq!(tolerance.unwrap().evaluate(), Some(dec("0.002")));
    assert_eq!(currency.as_str(), "RGAGX");
}

#[test]
fn reads_pad_note_document_price_event_and_query() {
    let file = parse(concat!(
        "2014-06-01 pad Assets:BofA:Checking Equity:Opening-Balances\n",
        "2013-11-03 note Liabilities:CreditCard \"Called about fraudulent card.\"\n",
        "2013-11-03 document Liabilities:CreditCard \"/home/joe/stmts/apr-2014.pdf\" #scan ^stmt\n",
        "2014-07-09 price HOOL 579.18 USD\n",
        "2014-07-09 event \"location\" \"Paris, France\"\n",
        "2014-07-09 query \"france-balances\" \"\n  SELECT account, sum(position)\"\n",
    ));
    assert_eq!(file.diagnostics, vec![]);
    let kinds: Vec<&DatedKind> = file.dated().map(|d| &d.kind).collect();
    assert!(
        matches!(kinds[0], DatedKind::Pad { source, .. } if source.as_str() == "Equity:Opening-Balances")
    );
    assert!(
        matches!(kinds[1], DatedKind::Note { text, .. } if text == "Called about fraudulent card.")
    );
    assert!(
        matches!(kinds[2], DatedKind::Document { tags, links, .. } if tags.len() == 1 && links.len() == 1)
    );
    assert!(matches!(kinds[3], DatedKind::Price { quote, .. } if quote.as_str() == "USD"));
    assert!(matches!(kinds[4], DatedKind::Event { value, .. } if value == "Paris, France"));
    assert!(matches!(kinds[5], DatedKind::Query { sql, .. } if sql.contains("\n  SELECT")));
}

#[test]
fn reads_custom_values_of_every_type() {
    let d = only_dated(
        "2014-07-09 custom \"budget\" \"...\" TRUE 45.30 USD 2014-01-01 Assets:Cash 3 FALSE\n",
    );
    let DatedKind::Custom { name, values } = d.kind else {
        panic!()
    };
    assert_eq!(name, "budget");
    assert!(matches!(values[0], CustomValue::String(_)));
    assert_eq!(values[1], CustomValue::Bool(true));
    assert!(matches!(values[2], CustomValue::Amount(_, ref c) if c.as_str() == "USD"));
    assert!(matches!(values[3], CustomValue::Date(_)));
    assert!(matches!(values[4], CustomValue::Account(_)));
    assert!(matches!(values[5], CustomValue::Number(_)));
    assert_eq!(values[6], CustomValue::Bool(false));
}

#[test]
fn rejects_a_custom_value_of_unknown_type() {
    assert_eq!(
        codes("2014-07-09 custom \"budget\" #tag\n"),
        vec![Code::UnexpectedToken]
    );
}

#[test]
fn reads_metadata_on_directives_and_postings() {
    let d = only_dated(concat!(
        "2013-08-26 * \"Buying some shares of Hooli\"\n",
        "  statement: \"confirmation-826453.pdf\"\n",
        "  Assets:BTrade:HOOLI 10 HOOL {498.45 USD}\n",
        "    decision: \"scheduled\"\n",
        "  Assets:BTrade:Cash\n",
    ));
    assert_eq!(d.meta[0].key, "statement");
    let DatedKind::Transaction(t) = d.kind else {
        panic!()
    };
    assert_eq!(t.postings[0].meta[0].key, "decision");
    assert!(t.postings[1].meta.is_empty());
}

#[test]
fn reads_metadata_values_of_every_type() {
    let d = only_dated(concat!(
        "2013-03-14 open Assets:BTrade:HOOLI\n",
        "  a-string: \"taxable\"\n",
        "  account: Assets:Cash\n",
        "  currency: USD\n",
        "  date: 2014-01-01\n",
        "  tag: #trip\n",
        "  link: ^inv\n",
        "  number: 12.5\n",
        "  amount: 12.5 USD\n",
        "  flag: TRUE\n",
        "  empty:\n",
    ));
    let values: Vec<&MetaValue> = d.meta.iter().map(|m| &m.value).collect();
    assert!(matches!(values[0], MetaValue::String(_)));
    assert!(matches!(values[1], MetaValue::Account(_)));
    assert!(matches!(values[2], MetaValue::Currency(_)));
    assert!(matches!(values[3], MetaValue::Date(_)));
    assert!(matches!(values[4], MetaValue::Tag(_)));
    assert!(matches!(values[5], MetaValue::Link(_)));
    assert!(matches!(values[6], MetaValue::Number(_)));
    assert!(matches!(values[7], MetaValue::Amount(..)));
    assert_eq!(values[8], &MetaValue::Bool(true));
    assert_eq!(values[9], &MetaValue::Empty);
}

#[test]
fn rejects_postings_under_a_directive_that_is_not_a_transaction() {
    assert_eq!(
        codes("2013-03-14 open Assets:A\n  Assets:B 10 USD\n"),
        vec![Code::UnexpectedToken]
    );
}

#[test]
fn reads_undated_directives() {
    let file = parse(concat!(
        "option \"title\" \"Ed's Personal Ledger\"\n",
        "plugin \"beancount.plugins.module_name\"\n",
        "plugin \"beancount.plugins.module_name\" \"configuration data\"\n",
        "include \"path/to/include/file.beancount\"\n",
        "pushtag #berlin-trip-2014\n",
        "poptag #berlin-trip-2014\n",
    ));
    assert_eq!(file.diagnostics, vec![]);
    let all: Vec<&Undated> = file.undated().collect();
    assert!(matches!(all[0], Undated::Option { name, .. } if name == "title"));
    assert!(matches!(all[1], Undated::Plugin { config: None, .. }));
    assert!(matches!(
        all[2],
        Undated::Plugin {
            config: Some(_),
            ..
        }
    ));
    assert!(matches!(all[3], Undated::Include { .. }));
    assert!(matches!(all[4], Undated::PushTag(_)));
    assert!(matches!(all[5], Undated::PopTag(_)));
}

#[test]
fn reads_strings_split_over_lines_and_escaped_quotes() {
    let d =
        only_dated("2013-11-03 note Assets:Cash \"first line\nsecond \\\"quoted\\\" \\\\ \\n\"\n");
    let DatedKind::Note { text, .. } = d.kind else {
        panic!()
    };
    assert_eq!(text, "first line\nsecond \"quoted\" \\ \\n");
}

#[test]
fn reports_an_unterminated_string() {
    assert_eq!(
        codes("2013-11-03 note Assets:Cash \"never closed\n"),
        vec![Code::UnterminatedString]
    );
}

#[test]
fn keeps_comments_and_ignores_org_mode_headings() {
    let file = parse(concat!(
        "* Banking\n",
        "** Bank of America\n",
        "; I paid and left the taxi\n",
        "\n",
        "2003-01-05 open Assets:US:BofA:Checking ; inline\n",
    ));
    assert_eq!(file.diagnostics, vec![]);
    let kinds: Vec<&ItemKind> = file.items.iter().map(|i| &i.kind).collect();
    assert!(matches!(kinds[0], ItemKind::Ignored(t) if t == "* Banking"));
    assert!(matches!(kinds[1], ItemKind::Ignored(_)));
    assert!(matches!(kinds[2], ItemKind::Comment(_)));
    assert!(matches!(kinds[3], ItemKind::Blank));
    let ItemKind::Dated(d) = kinds[4] else {
        panic!()
    };
    assert_eq!(d.comment.as_deref(), Some("; inline"));
}

#[test]
fn keeps_comments_inside_a_transaction() {
    let d = only_dated(concat!(
        "2015-01-01 * \"Taxi\"\n",
        "  ; before the first posting\n",
        "  Assets:Cash -20 USD ; inline comment\n",
        "  Expenses:Taxi\n",
        "  ; after the last posting\n",
    ));
    let DatedKind::Transaction(t) = &d.kind else {
        panic!()
    };
    assert_eq!(
        t.postings[0].comments.before,
        ["; before the first posting"]
    );
    assert_eq!(
        t.postings[0].comments.trailing.as_deref(),
        Some("; inline comment")
    );
    assert_eq!(d.tail_comments, ["; after the last posting"]);
}

#[test]
fn a_blank_line_ends_a_transaction() {
    let file = parse("2015-01-01 *\n  Assets:Cash -20 USD\n\n  Expenses:Taxi\n");
    assert_eq!(
        file.diagnostics.iter().map(|d| d.code).collect::<Vec<_>>(),
        vec![Code::StrayIndentedLine]
    );
}

#[test]
fn checks_account_and_currency_names() {
    assert_eq!(
        codes("2014-01-01 open Assets:us:bank\n"),
        vec![Code::InvalidAccount]
    );
    assert_eq!(
        codes("2014-01-01 open Assets\n"),
        vec![Code::InvalidAccount]
    );
    assert_eq!(
        codes("2014-01-01 commodity USd\n"),
        vec![Code::InvalidCurrency]
    );
    assert_eq!(
        codes("2014-01-01 commodity ABCDEFGHIJKLMNOPQRSTUVWXY\n"),
        vec![Code::InvalidCurrency]
    );
    assert_eq!(codes("2014-01-01 commodity HOME_MAYST\n"), vec![]);
    assert_eq!(codes("2014-01-01 commodity RBF1005\n"), vec![]);
    assert_eq!(codes("2014-01-01 open Equity:Retained-Earnings\n"), vec![]);
    assert_eq!(codes("2014-01-01 open Assets:2024:Bank\n"), vec![]);
}

#[test]
fn recovers_after_an_error_and_keeps_the_text() {
    let src = "2014-01-01 open Assets:Cash\n2014-01-02 bogus Assets:Cash\n  meta: 1\n2014-01-03 close Assets:Cash\n";
    let file = parse(src);
    assert_eq!(file.diagnostics.len(), 1);
    assert_eq!(file.diagnostics[0].code, Code::UnknownDirective);
    assert_eq!(file.dated().count(), 2);
    let ItemKind::Invalid(text) = &file.items[1].kind else {
        panic!()
    };
    assert_eq!(text, "2014-01-02 bogus Assets:Cash\n  meta: 1");
}

#[test]
fn reports_unknown_undated_keywords_and_stray_lines() {
    assert_eq!(codes("frobnicate \"x\"\n"), vec![Code::UnknownDirective]);
    assert_eq!(
        codes("  Assets:Cash 1 USD\n"),
        vec![Code::StrayIndentedLine]
    );
    assert_eq!(codes("  ; an indented comment is fine\n"), vec![]);
}

#[test]
fn reports_text_after_the_end_of_a_directive() {
    assert_eq!(
        codes("2014-01-01 close Assets:Cash extra\n"),
        vec![Code::UnexpectedToken]
    );
    assert_eq!(
        codes("2014-01-01open Assets:Cash\n"),
        vec![Code::UnexpectedToken]
    );
    assert_eq!(codes("2014-01-01 * \"x\" @\n"), vec![Code::UnexpectedToken]);
}

#[test]
fn reports_bad_numbers() {
    assert_eq!(
        codes("2014-01-01 price HOOL USD\n"),
        vec![Code::InvalidNumber]
    );
    assert_eq!(
        codes("2014-01-01 balance Assets:Cash (1 USD\n"),
        vec![Code::InvalidNumber]
    );
    assert_eq!(
        codes("2014-01-01 balance Assets:Cash 99999999999999999999999999999999 USD\n"),
        vec![Code::InvalidNumber]
    );
}

#[test]
fn accepts_windows_line_breaks() {
    let file = parse("2014-01-01 open Assets:Cash\r\n2014-01-02 close Assets:Cash\r\n");
    assert_eq!(file.diagnostics, vec![]);
    assert_eq!(file.dated().count(), 2);
}

#[test]
fn positions_point_at_the_problem() {
    let src = "2014-01-01 open Assets:Cash\n2014-01-02 open Assets:cash\n";
    let file = parse(src);
    let span = file.diagnostics[0].span;
    assert_eq!(&src[span.start..span.end], "Assets:cash");
    let index = beanrs::syntax::LineIndex::new(src);
    let at = index.line_col(src, span.start);
    assert_eq!((at.line, at.column), (2, 17));
    assert_eq!(
        beanrs::syntax::Code::InvalidAccount.as_str(),
        "syntax/invalid-account"
    );
}
