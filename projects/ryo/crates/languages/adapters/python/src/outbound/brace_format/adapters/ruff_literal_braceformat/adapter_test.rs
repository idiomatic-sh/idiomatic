//! Regression cases for ruff literal braceformat bindings.
use super::service::BraceGrammarService;
use super::service::ParseBraces as _;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::format_syntax::types::FormatInput;
use crate::domain::raw_format::types::{
    BraceFieldContext, BraceFormatError, BraceFormatResult, BraceSelector,
};
use crate::fixtures::contract::QuietKit;
use crate::outbound::brace_format::factory::ruff_literal_braceformat;
use crate::outbound::brace_format::fixtures::contract::check;
use crate::outbound::brace_format::interface::BraceFormatOutboundPort as _;

fn preserves_selector_kinds_duplicates_and_nested_order() {
    let parsed = BraceGrammarService::new(QuietKit)
        .parse(FormatInput("{{{key!r:{width}} {} {2} {2}"))
        .expect("valid format");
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
    let parsed = BraceGrammarService::new(QuietKit)
        .parse(FormatInput("{thing:.{width}q} {plain:} {absent}"))
        .expect("valid format");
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
        matches!(ruff_literal_braceformat(QuietKit).parse(FormatInput("{{}}")), BraceFormatResult::Parsed(parsed) if parsed.fields.is_empty())
    );
    assert!(matches!(
        ruff_literal_braceformat(QuietKit).parse(FormatInput("{key..name}")),
        BraceFormatResult::Malformed(BraceFormatError::EmptyAttribute)
    ));
    let huge = format!(
        "{{{}}}",
        "9".repeat(usize::try_from(usize::BITS).unwrap_or(usize::MAX) / 3 + 2)
    );
    assert!(
        matches!(ruff_literal_braceformat(QuietKit).parse(FormatInput(&huge)), BraceFormatResult::Parsed(parsed) if matches!(&parsed.fields[0].selector, BraceSelector::Keyword(_)))
    );
    let above_number = "{9223372036854775808}";
    if usize::BITS >= i64::BITS {
        assert!(matches!(
            ruff_literal_braceformat(QuietKit).parse(FormatInput(above_number)),
            BraceFormatResult::Parsed(parsed)
                if matches!(parsed.fields.first().map(|field| &field.selector), Some(BraceSelector::Index { overflow: crate::domain::raw_format::types::SelectorRange::Overflow, text, .. }) if text.0 == "9223372036854775808")
        ));
    } else {
        assert!(matches!(
            ruff_literal_braceformat(QuietKit).parse(FormatInput(above_number)),
            BraceFormatResult::Parsed(parsed)
                if matches!(parsed.fields.first().map(|field| &field.selector), Some(BraceSelector::Keyword(_)))
        ));
    }
    assert!(
        matches!(ruff_literal_braceformat(QuietKit).parse(FormatInput(r"\N{snowman}")), BraceFormatResult::Parsed(parsed) if parsed.fields.is_empty())
    );
}

fn reports_nesting_and_unmatched_braces() {
    assert!(matches!(
        BraceGrammarService::new(QuietKit).parse(FormatInput("{x:{y:{z}}}")),
        Err(BraceFormatError::PlaceholderRecursionExceeded)
    ));
    assert!(matches!(
        BraceGrammarService::new(QuietKit).parse(FormatInput("{x")),
        Err(BraceFormatError::UnmatchedBracket)
    ));
    assert!(matches!(
        BraceGrammarService::new(QuietKit).parse(FormatInput("x}")),
        Err(BraceFormatError::MissingStartBracket)
    ));
}

fn full_selector_paths_and_conversions_survive_spec_retention() {
    let BraceFormatResult::Parsed(parsed) =
        ruff_literal_braceformat(QuietKit).parse(FormatInput("{0.value!s:{width!r:q}}"))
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
    /// Reuse the selected grammar and preserve its failure kind.
    SelectedGrammar,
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
        name: CaseName("selected_grammar_is_reused_and_its_failure_is_preserved"),
        word: Word::Succeeds,
        input: || Body::SelectedGrammar,
        expect: Expect::Value(()),
    },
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
        Body::SelectedGrammar => selected_grammar(),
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
    check(&ruff_literal_braceformat(QuietKit));
    run(CASES, Word::Succeeds, |given| {
        body(given);
        Ok(())
    });
}

/// Return two different diagnoses for the same well-formed input.
#[derive(Default)]
struct RejectKeyword(std::sync::atomic::AtomicBool);

impl super::service::ParseBraces for RejectKeyword {
    fn parse(
        &self,
        input: FormatInput<'_>,
    ) -> Result<crate::domain::raw_format::types::ParsedBraceFormat, BraceFormatError> {
        assert_eq!(input, FormatInput("{name}"));
        if self.0.swap(true, std::sync::atomic::Ordering::Relaxed) {
            Err(BraceFormatError::EmptyAttribute)
        } else {
            Err(BraceFormatError::UnknownConversion)
        }
    }
}

/// Confirm that the adapter retains its grammar across consecutive requests.
fn selected_grammar() {
    let parser = super::adapter::BraceFormatRuffLiteralBraceformatAdapter::new(
        RejectKeyword::default(),
        QuietKit,
    );
    for expected in [
        BraceFormatError::UnknownConversion,
        BraceFormatError::EmptyAttribute,
    ] {
        assert_eq!(
            parser.parse(FormatInput("{name}")),
            BraceFormatResult::Malformed(expected)
        );
    }
}
