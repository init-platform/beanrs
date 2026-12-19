//! Naming rules for accounts, currencies, tags, links and flags.

use beanrs::syntax::{Account, Code, Currency, Flag, Link, Tag};

#[test]
fn an_account_knows_its_root_components_and_parent() {
    let a = Account::parse("Assets:US:BofA:Checking").unwrap();
    assert_eq!(a.root(), "Assets");
    assert_eq!(
        a.components().collect::<Vec<_>>(),
        ["Assets", "US", "BofA", "Checking"]
    );
    assert_eq!(a.parent().unwrap().as_str(), "Assets:US:BofA");
    assert_eq!(Account::parse("Assets:US").unwrap().parent(), None);
    assert_eq!(a.to_string(), "Assets:US:BofA:Checking");
}

#[test]
fn an_account_is_within_itself_and_its_ancestors_only() {
    let a = Account::parse("Assets:Investing:Apple").unwrap();
    assert!(a.is_within("Assets:Investing"));
    assert!(a.is_within("Assets:Investing:Apple"));
    assert!(!a.is_within("Assets:Invest"));
    assert!(!a.is_within("Liabilities"));
}

#[test]
fn account_components_allow_letters_digits_and_dashes_only() {
    assert!(Account::parse("Assets:Банк:Счёт").is_some());
    assert!(Account::parse("Assets:Bank_Account").is_none());
    assert!(Account::parse("Assets::Bank").is_none());
    assert!(Account::parse("assets:Bank").is_none());
    assert!(Account::parse("1Assets:Bank").is_none());
}

#[test]
fn currencies_follow_the_documented_rules() {
    for ok in [
        "USD",
        "AIRMILE",
        "RBF1005",
        "HOME_MAYST",
        "A",
        "BRK.B",
        "X'Y",
        "ABCDEFGHIJKLMNOPQRSTUVWX",
    ] {
        assert!(Currency::parse(ok).is_some(), "{ok}");
    }
    for bad in [
        "usd",
        "1USD",
        "USD-",
        "US D",
        "",
        "ABCDEFGHIJKLMNOPQRSTUVWXY",
    ] {
        assert!(Currency::parse(bad).is_none(), "{bad}");
    }
    assert_eq!(Currency::parse("EUR").unwrap().to_string(), "EUR");
}

#[test]
fn tags_and_links_need_a_name() {
    assert_eq!(Tag::parse("trip-2014").unwrap().to_string(), "trip-2014");
    assert_eq!(Link::parse("inv/17.a").unwrap().to_string(), "inv/17.a");
    assert!(Tag::parse("").is_none());
    assert!(Link::parse("a b").is_none());
}

#[test]
fn flags_are_symbols_or_capital_letters() {
    assert_eq!(Flag::parse('*'), Some(Flag::OK));
    assert_eq!(Flag::parse('!'), Some(Flag::WARNING));
    assert_eq!(Flag::parse('P'), Some(Flag::PADDING));
    assert_eq!(Flag::PADDING.to_string(), "P");
    assert!(Flag::parse('x').is_none());
}

#[test]
fn every_diagnostic_code_has_a_stable_name() {
    let all = [
        Code::UnexpectedToken,
        Code::UnknownDirective,
        Code::InvalidDate,
        Code::InvalidAccount,
        Code::InvalidCurrency,
        Code::InvalidNumber,
        Code::UnterminatedString,
        Code::UnknownBooking,
        Code::StrayIndentedLine,
    ];
    let names: std::collections::HashSet<&str> = all.iter().map(|c| c.as_str()).collect();
    assert_eq!(names.len(), all.len());
    assert!(names.iter().all(|n| n.starts_with("syntax/")));
}
