//! Regression cases for ruff literal braceformat bindings.
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::brace_grammar::interface::BraceGrammarServicePort;
use crate::domain::format_syntax::types::FormatInput;
use crate::domain::raw_format::types::{
    BraceFieldContext, BraceFormatError, BraceFormatResult, BraceSelector, ParsedBraceFormat,
};
use crate::fixtures::contract::QuietKit;
use crate::outbound::brace_format::interface::BraceFormatOutboundPort;

fn adapter() -> impl BraceFormatOutboundPort {
    super::factory::new(
        crate::domain::brace_grammar::factory::new(QuietKit),
        QuietKit,
    )
}

fn preserves_selector_kinds_duplicates_and_nested_order() {
    let BraceFormatResult::Parsed(parsed) =
        adapter().parse(FormatInput("{{{key!r:{width}} {} {2} {2}"))
    else {
        panic!("valid format");
    };
    assert_eq!(parsed.automatic_count.0, 1);
    assert_eq!(parsed.indexed_count.0, 2);
    assert_eq!(parsed.keyword_count.0, 2);
    assert_eq!(parsed.nested_field_count.0, 1);
    assert_eq!(parsed.fields[0].context, BraceFieldContext::Literal);
    assert_eq!(
        parsed.fields[0].selector,
        BraceSelector::Keyword(crate::domain::raw_format::types::BraceSelectorText(
            "key".into()
        ))
    );
    assert_eq!(
        parsed.fields[1].context,
        BraceFieldContext::FormatSpec {
            parent_ordinal: crate::domain::format_syntax::types::FormatFieldOrdinal(0)
        }
    );
    assert_eq!(
        parsed.fields[1].selector,
        BraceSelector::Keyword(crate::domain::raw_format::types::BraceSelectorText(
            "width".into()
        ))
    );
    assert_eq!(
        parsed.fields[2].selector,
        BraceSelector::Automatic {
            index: crate::domain::raw_format::types::BraceArgumentIndex(0),
            overflow: crate::domain::raw_format::types::SelectorRange::Representable
        }
    );
    assert_eq!(
        parsed.fields[3].selector,
        BraceSelector::Index {
            index: crate::domain::raw_format::types::BraceArgumentIndex(2),
            overflow: crate::domain::raw_format::types::SelectorRange::Representable,
            text: crate::domain::raw_format::types::BraceSelectorText("2".into())
        }
    );
    assert_eq!(
        parsed.fields[4].selector,
        BraceSelector::Index {
            index: crate::domain::raw_format::types::BraceArgumentIndex(2),
            overflow: crate::domain::raw_format::types::SelectorRange::Representable,
            text: crate::domain::raw_format::types::BraceSelectorText("2".into())
        }
    );
}

fn retains_decoded_spec_text_and_explicit_empty_colon() {
    let BraceFormatResult::Parsed(parsed) =
        adapter().parse(FormatInput("{thing:.{width}q} {plain:} {absent}"))
    else {
        panic!("valid format");
    };
    assert_eq!(
        parsed.fields[0]
            .format_spec
            .as_ref()
            .map(|text| text.0.as_str()),
        Some(".{width}q")
    );
    assert_eq!(
        parsed.fields[1].context,
        BraceFieldContext::FormatSpec {
            parent_ordinal: crate::domain::format_syntax::types::FormatFieldOrdinal(0)
        }
    );
    assert_eq!(parsed.fields[1].format_spec, None);
    assert_eq!(
        parsed.fields[2]
            .format_spec
            .as_ref()
            .map(|text| text.0.as_str()),
        Some("")
    );
    assert_eq!(parsed.fields[3].format_spec, None);
}

fn distinguishes_valid_empty_from_malformed_and_digit_keyword() {
    assert!(
        matches!(adapter().parse(FormatInput("{{}}")), BraceFormatResult::Parsed(parsed) if parsed.fields.is_empty())
    );
    assert!(matches!(
        adapter().parse(FormatInput("{key..name}")),
        BraceFormatResult::Malformed(BraceFormatError::EmptyAttribute)
    ));
    let huge = format!(
        "{{{}}}",
        "9".repeat(usize::try_from(usize::BITS).unwrap_or(usize::MAX) / 3 + 2)
    );
    assert!(
        matches!(adapter().parse(FormatInput(&huge)), BraceFormatResult::Parsed(parsed) if matches!(&parsed.fields[0].selector, BraceSelector::Keyword(_)))
    );
    let above_number = "{9223372036854775808}";
    if usize::BITS >= i64::BITS {
        assert!(matches!(
            adapter().parse(FormatInput(above_number)),
            BraceFormatResult::Parsed(parsed)
                if matches!(parsed.fields.first().map(|field| &field.selector), Some(BraceSelector::Index { overflow: crate::domain::raw_format::types::SelectorRange::Overflow, text, .. }) if text.0 == "9223372036854775808")
        ));
    } else {
        assert!(matches!(
            adapter().parse(FormatInput(above_number)),
            BraceFormatResult::Parsed(parsed)
                if matches!(parsed.fields.first().map(|field| &field.selector), Some(BraceSelector::Keyword(_)))
        ));
    }
    assert!(
        matches!(adapter().parse(FormatInput(r"\N{snowman}")), BraceFormatResult::Parsed(parsed) if parsed.fields.is_empty())
    );
}

fn reports_nesting_and_unmatched_braces() {
    assert!(matches!(
        adapter().parse(FormatInput("{x:{y:{z}}}")),
        BraceFormatResult::Malformed(BraceFormatError::PlaceholderRecursionExceeded)
    ));
    assert!(matches!(
        adapter().parse(FormatInput("{x")),
        BraceFormatResult::Malformed(BraceFormatError::UnmatchedBracket)
    ));
    assert!(matches!(
        adapter().parse(FormatInput("x}")),
        BraceFormatResult::Malformed(BraceFormatError::MissingStartBracket)
    ));
}

fn full_selector_paths_and_conversions_survive_spec_retention() {
    let BraceFormatResult::Parsed(parsed) = adapter().parse(FormatInput("{0.value!s:{width!r:q}}"))
    else {
        panic!("valid brace grammar");
    };
    assert_eq!(parsed.fields[0].selector_text.0, "0.value");
    assert_eq!(
        parsed.fields[0].conversion,
        Some(crate::domain::format_syntax::types::FormatCharacter('s'))
    );
    assert_eq!(parsed.fields[1].selector_text.0, "width");
    assert_eq!(
        parsed.fields[1].conversion,
        Some(crate::domain::format_syntax::types::FormatCharacter('r'))
    );
    assert_eq!(
        parsed.fields[1]
            .format_spec
            .as_ref()
            .map(|text| text.0.as_str()),
        Some("q")
    );
}

/// Which of the file's cases a row runs.
#[derive(Clone, Copy, Debug)]
enum Body {
    /// The case `preserves_selector_kinds_duplicates_and_nested_order`.
    PreservesSelectorKindsDuplicatesAndNestedOrder,
    /// The case `retains_decoded_spec_text_and_explicit_empty_colon`.
    RetainsDecodedSpecTextAndExplicitEmptyColon,
    /// The case `distinguishes_valid_empty_from_malformed_and_digit_keyword`.
    DistinguishesValidEmptyFromMalformedAndDigitKeyword,
    /// The case `reports_nesting_and_unmatched_braces`.
    ReportsNestingAndUnmatchedBraces,
    /// The case `full_selector_paths_and_conversions_survive_spec_retention`.
    FullSelectorPathsAndConversionsSurviveSpecRetention,
}

/// The rows of the cases whose bodies assert for themselves.
const CASES: &[Case<Body, (), ()>] = &[
    Case {
        name: CaseName("preserves_selector_kinds_duplicates_and_nested_order"),
        word: Word::Succeeds,
        input: || Body::PreservesSelectorKindsDuplicatesAndNestedOrder,
        expect: Expect::Value(()),
    },
    Case {
        name: CaseName("retains_decoded_spec_text_and_explicit_empty_colon"),
        word: Word::Succeeds,
        input: || Body::RetainsDecodedSpecTextAndExplicitEmptyColon,
        expect: Expect::Value(()),
    },
    Case {
        name: CaseName("distinguishes_valid_empty_from_malformed_and_digit_keyword"),
        word: Word::Succeeds,
        input: || Body::DistinguishesValidEmptyFromMalformedAndDigitKeyword,
        expect: Expect::Value(()),
    },
    Case {
        name: CaseName("reports_nesting_and_unmatched_braces"),
        word: Word::Succeeds,
        input: || Body::ReportsNestingAndUnmatchedBraces,
        expect: Expect::Value(()),
    },
    Case {
        name: CaseName("full_selector_paths_and_conversions_survive_spec_retention"),
        word: Word::Succeeds,
        input: || Body::FullSelectorPathsAndConversionsSurviveSpecRetention,
        expect: Expect::Value(()),
    },
];

/// Runs the body of one case.
fn body(given: Body) {
    match given {
        Body::PreservesSelectorKindsDuplicatesAndNestedOrder => {
            preserves_selector_kinds_duplicates_and_nested_order();
        }
        Body::RetainsDecodedSpecTextAndExplicitEmptyColon => {
            retains_decoded_spec_text_and_explicit_empty_colon();
        }
        Body::DistinguishesValidEmptyFromMalformedAndDigitKeyword => {
            distinguishes_valid_empty_from_malformed_and_digit_keyword();
        }
        Body::ReportsNestingAndUnmatchedBraces => reports_nesting_and_unmatched_braces(),
        Body::FullSelectorPathsAndConversionsSurviveSpecRetention => {
            full_selector_paths_and_conversions_survive_spec_retention();
        }
    }
}

#[test]
fn succeeds() {
    crate::outbound::brace_format::fixtures::contract::check(&super::factory::new(
        crate::domain::brace_grammar::factory::new(QuietKit),
        QuietKit,
    ));
    let wiring = [Case {
        name: CaseName("the bound grammar supplies the diagnostic"),
        word: Word::Succeeds,
        input: || FormatInput("{name}"),
        expect: Expect::Value(BraceFormatResult::Malformed(
            BraceFormatError::MissingStartBracket,
        )),
    }];
    cases::run(&wiring, Word::Succeeds, |input| {
        Ok::<_, ()>(super::factory::new(RefusingGrammar, QuietKit).parse(input))
    });
    cases::run(CASES, Word::Succeeds, |given| {
        body(given);
        Ok(())
    });
}

/// A substitute that reports an error for a normally valid field.
struct RefusingGrammar;

impl BraceGrammarServicePort for RefusingGrammar {
    fn parse_braces(&self, input: FormatInput<'_>) -> Result<ParsedBraceFormat, BraceFormatError> {
        assert_eq!(input, FormatInput("{name}"));
        Err(BraceFormatError::MissingStartBracket)
    }
}
