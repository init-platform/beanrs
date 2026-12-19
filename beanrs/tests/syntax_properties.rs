//! Properties that hold for any input text.

use beanrs::syntax::{format, parse};
use proptest::prelude::*;

/// Pieces of Beancount text, so random input often looks like a journal.
fn fragment() -> impl Strategy<Value = String> {
    prop_oneof![
        Just("2020-01-01 ".to_owned()),
        Just("open ".to_owned()),
        Just("* ".to_owned()),
        Just("balance ".to_owned()),
        Just("Assets:Cash ".to_owned()),
        Just("Expenses:Food".to_owned()),
        Just(" 10.50 ".to_owned()),
        Just("-3 ".to_owned()),
        Just("EUR".to_owned()),
        Just(" {1 USD, \"x\"}".to_owned()),
        Just(" @ 2 USD".to_owned()),
        Just("\"text\" ".to_owned()),
        Just("#tag ".to_owned()),
        Just("; note".to_owned()),
        Just("key: 1".to_owned()),
        Just("\n".to_owned()),
        Just("\n  ".to_owned()),
        Just("(".to_owned()),
        Just("\"".to_owned()),
        "[ -~]{0,6}",
    ]
}

fn journal() -> impl Strategy<Value = String> {
    prop::collection::vec(fragment(), 0..40).prop_map(|parts| parts.concat())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]

    #[test]
    fn parsing_never_panics_and_spans_are_in_bounds(text in journal()) {
        let file = parse(&text);
        for d in &file.diagnostics {
            prop_assert!(d.span.start <= d.span.end && d.span.end <= text.len());
        }
        for item in &file.items {
            prop_assert!(item.span.end <= text.len());
        }
    }

    #[test]
    fn formatting_is_stable(text in journal()) {
        let once = format(&parse(&text));
        let twice = format(&parse(&once));
        prop_assert_eq!(twice, once);
    }

    #[test]
    fn formatting_keeps_the_number_of_problems(text in journal()) {
        let before = parse(&text).diagnostics.len();
        let after = parse(&format(&parse(&text))).diagnostics.len();
        prop_assert_eq!(after, before);
    }
}
