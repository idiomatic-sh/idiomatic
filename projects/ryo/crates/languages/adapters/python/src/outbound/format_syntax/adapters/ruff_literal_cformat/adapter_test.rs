//! Regression cases for ruff literal cformat bindings.
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::format_syntax::interface::FormatSyntax as _;
use crate::fixtures::contract::QuietKit;
use crate::outbound::format_syntax::factory::ruff_literal_cformat;
use crate::outbound::format_syntax::fixtures::contract::check;

use crate::domain::format_syntax::types::{
    FormatArgument, FormatDialect, FormatErrorKind, FormatParseError, FormatParseResult,
    FormatQuantityMode, FormatSummary, ParsedFormat,
};
use crate::outbound::format_syntax::interface::FormatSyntaxOutboundPort as _;

fn parsed(source: &str) -> ParsedFormat {
    match ruff_literal_cformat(
        crate::composition::format_syntax(crate::model_names(&QuietKit), QuietKit),
        QuietKit,
    )
    .parse(
        crate::domain::format_syntax::types::FormatInput(source),
        FormatDialect::PercentString,
    ) {
        FormatParseResult::Parsed(parsed) => parsed,
        FormatParseResult::Malformed(_) | FormatParseResult::Unavailable => {
            panic!("expected parsed format for {source:?}, got a non-parsed result")
        }
    }
}

fn escaped_percent_is_a_valid_zero_field_format() {
    let result = parsed("100%%");
    assert_eq!(result.fields.len(), 0_usize);
    assert_eq!(result.summary, FormatSummary::default());
}

fn dynamic_width_and_precision_each_consume_positional_values() {
    let result = parsed("%*.*s");
    assert_eq!(result.summary.positional_consumption.0, 3);
    assert!(bool::from(result.summary.dynamic_width));
    assert!(bool::from(result.summary.dynamic_precision));
    assert_eq!(result.fields[0].width, FormatQuantityMode::Star);
    assert_eq!(result.fields[0].precision, FormatQuantityMode::Star);
}

fn repeated_mapping_keys_and_mixed_positional_fields_are_preserved() {
    let result = parsed("%(name)s %(name)r %s");
    assert_eq!(result.fields.len(), 3);
    assert_eq!(
        result.fields[0].argument,
        FormatArgument::Mapping(crate::domain::format_syntax::types::FormatMappingKey(
            "name".to_owned()
        ))
    );
    assert_eq!(
        result.fields[1].argument,
        FormatArgument::Mapping(crate::domain::format_syntax::types::FormatMappingKey(
            "name".to_owned()
        ))
    );
    assert_eq!(result.fields[2].argument, FormatArgument::Positional);
    assert_eq!(result.summary.positional_consumption.0, 1);
    assert!(bool::from(result.summary.mapping_present));
}

fn malformed_percent_and_unicode_error_indices_use_scalar_offsets() {
    assert_eq!(
        ruff_literal_cformat(
            crate::composition::format_syntax(crate::model_names(&QuietKit), QuietKit),
            QuietKit
        )
        .parse(
            crate::domain::format_syntax::types::FormatInput("é%"),
            FormatDialect::PercentString
        ),
        FormatParseResult::Malformed(FormatParseError {
            kind: FormatErrorKind::IncompleteFormat,
            character: None,
            index: crate::domain::format_syntax::types::FormatScalarIndex(2),
        }),
    );
    assert_eq!(
        ruff_literal_cformat(
            crate::composition::format_syntax(crate::model_names(&QuietKit), QuietKit),
            QuietKit
        )
        .parse(
            crate::domain::format_syntax::types::FormatInput("é%n"),
            FormatDialect::PercentString
        ),
        FormatParseResult::Malformed(FormatParseError {
            kind: FormatErrorKind::UnsupportedFormatCharacter,
            character: Some(crate::domain::format_syntax::types::FormatCharacter('n')),
            index: crate::domain::format_syntax::types::FormatScalarIndex(2),
        }),
    );
}

fn unmatched_mapping_and_overflow_are_diagnostics() {
    assert!(matches!(
        ruff_literal_cformat(
            crate::composition::format_syntax(crate::model_names(&QuietKit), QuietKit),
            QuietKit
        )
        .parse(
            crate::domain::format_syntax::types::FormatInput("%(name"),
            FormatDialect::PercentString
        ),
        FormatParseResult::Malformed(FormatParseError {
            kind: FormatErrorKind::UnmatchedKeyParentheses,
            ..
        })
    ));
    assert!(matches!(
        ruff_literal_cformat(
            crate::composition::format_syntax(crate::model_names(&QuietKit), QuietKit),
            QuietKit
        )
        .parse(
            crate::domain::format_syntax::types::FormatInput("%999999999999999999999s"),
            FormatDialect::PercentString
        ),
        FormatParseResult::Malformed(FormatParseError {
            kind: FormatErrorKind::WidthOrPrecisionTooLarge,
            ..
        })
    ));
    assert_eq!(
        ruff_literal_cformat(
            crate::composition::format_syntax(crate::model_names(&QuietKit), QuietKit),
            QuietKit
        )
        .parse(
            crate::domain::format_syntax::types::FormatInput("%*"),
            FormatDialect::PercentString
        ),
        FormatParseResult::Malformed(FormatParseError {
            kind: FormatErrorKind::IncompleteFormat,
            character: None,
            index: crate::domain::format_syntax::types::FormatScalarIndex(0),
        }),
    );
    assert!(matches!(
        ruff_literal_cformat(
            crate::composition::format_syntax(crate::model_names(&QuietKit), QuietKit),
            QuietKit
        )
        .parse(
            crate::domain::format_syntax::types::FormatInput("%b"),
            FormatDialect::PercentString
        ),
        FormatParseResult::Malformed(FormatParseError {
            kind: FormatErrorKind::UnsupportedFormatCharacter,
            character: Some(crate::domain::format_syntax::types::FormatCharacter('b')),
            ..
        })
    ));
}

fn flags_are_preserved_without_reordering_the_grammar_or_applying_precedence() {
    let plain = parsed("%s");
    assert_eq!(
        crate::composition::format_syntax(crate::model_names(&QuietKit), QuietKit)
            .flag_text(plain.fields[0].flags)
            .0,
        ""
    );
    let combined = parsed("%0- +#10r");
    assert_eq!(
        crate::composition::format_syntax(crate::model_names(&QuietKit), QuietKit)
            .flag_text(combined.fields[0].flags)
            .0,
        " #+-0"
    );
    assert_eq!(combined.fields[0].width, FormatQuantityMode::Fixed);
    assert_eq!(combined.fields[0].precision, FormatQuantityMode::None);
    let repeated = parsed("%##00--++  r");
    assert_eq!(repeated.fields[0].flags, combined.fields[0].flags);
    assert_eq!(repeated.fields[0].width, FormatQuantityMode::None);
    let zero = parsed("%0s");
    assert_eq!(
        crate::composition::format_syntax(crate::model_names(&QuietKit), QuietKit)
            .flag_text(zero.fields[0].flags)
            .0,
        "0"
    );
    assert_eq!(zero.fields[0].width, FormatQuantityMode::None);
    assert_eq!(parsed("%%").fields.len(), 0_usize);
}

/// Which of the file's cases a row runs.
#[derive(Clone, Copy, Debug)]
enum Body {
    /// Reuse the selected grammar and preserve its failure kind.
    SelectedGrammar,
    /// The case `escaped_percent_is_a_valid_zero_field_format`.
    EscapedPercentIsAValidZeroFieldFormat,
    /// The case `dynamic_width_and_precision_each_consume_positional_values`.
    DynamicWidthAndPrecisionEachConsumePositionalValues,
    /// The case `repeated_mapping_keys_and_mixed_positional_fields_are_preserved`.
    RepeatedMappingKeysAndMixedPositionalFieldsArePreserved,
    /// The case `malformed_percent_and_unicode_error_indices_use_scalar_offsets`.
    MalformedPercentAndUnicodeErrorIndicesUseScalarOffsets,
    /// The case `unmatched_mapping_and_overflow_are_diagnostics`.
    UnmatchedMappingAndOverflowAreDiagnostics,
    /// The case `flags_are_preserved_without_reordering_the_grammar_or_applying_precedence`.
    FlagsArePreservedWithoutReorderingTheGrammarOrApplyingPrecedence,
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
        name: CaseName("escaped_percent_is_a_valid_zero_field_format"),
        word: Word::Succeeds,
        input: || Body::EscapedPercentIsAValidZeroFieldFormat,
        expect: Expect::Value(()),
    },
    Case {
        name: CaseName("dynamic_width_and_precision_each_consume_positional_values"),
        word: Word::Succeeds,
        input: || Body::DynamicWidthAndPrecisionEachConsumePositionalValues,
        expect: Expect::Value(()),
    },
    Case {
        name: CaseName("repeated_mapping_keys_and_mixed_positional_fields_are_preserved"),
        word: Word::Succeeds,
        input: || Body::RepeatedMappingKeysAndMixedPositionalFieldsArePreserved,
        expect: Expect::Value(()),
    },
    Case {
        name: CaseName("malformed_percent_and_unicode_error_indices_use_scalar_offsets"),
        word: Word::Succeeds,
        input: || Body::MalformedPercentAndUnicodeErrorIndicesUseScalarOffsets,
        expect: Expect::Value(()),
    },
    Case {
        name: CaseName("unmatched_mapping_and_overflow_are_diagnostics"),
        word: Word::Succeeds,
        input: || Body::UnmatchedMappingAndOverflowAreDiagnostics,
        expect: Expect::Value(()),
    },
    Case {
        name: CaseName("flags_are_preserved_without_reordering_the_grammar_or_applying_precedence"),
        word: Word::Succeeds,
        input: || Body::FlagsArePreservedWithoutReorderingTheGrammarOrApplyingPrecedence,
        expect: Expect::Value(()),
    },
];

/// Runs the body of one case.
fn body(given: Body) {
    match given {
        Body::SelectedGrammar => selected_grammar(),
        Body::EscapedPercentIsAValidZeroFieldFormat => {
            escaped_percent_is_a_valid_zero_field_format();
        }
        Body::DynamicWidthAndPrecisionEachConsumePositionalValues => {
            dynamic_width_and_precision_each_consume_positional_values();
        }
        Body::RepeatedMappingKeysAndMixedPositionalFieldsArePreserved => {
            repeated_mapping_keys_and_mixed_positional_fields_are_preserved();
        }
        Body::MalformedPercentAndUnicodeErrorIndicesUseScalarOffsets => {
            malformed_percent_and_unicode_error_indices_use_scalar_offsets();
        }
        Body::UnmatchedMappingAndOverflowAreDiagnostics => {
            unmatched_mapping_and_overflow_are_diagnostics();
        }
        Body::FlagsArePreservedWithoutReorderingTheGrammarOrApplyingPrecedence => {
            flags_are_preserved_without_reordering_the_grammar_or_applying_precedence();
        }
    }
}

#[test]
fn succeeds() {
    check_selected_flags();
    check(&ruff_literal_cformat(
        crate::composition::format_syntax(crate::model_names(&QuietKit), QuietKit),
        QuietKit,
    ));
    run(CASES, Word::Succeeds, |given| {
        body(given);
        Ok(())
    });
}

/// Accept an alternate spelling for the space-sign flag.
struct AlternateFlags;

impl crate::domain::format_syntax::interface::ReadFlags for AlternateFlags {
    fn insert_flag(
        &self,
        flags: &mut crate::domain::format_syntax::types::FormatFlags,
        character: crate::domain::format_syntax::types::FormatCharacter,
    ) -> crate::domain::format_syntax::types::FlagRecognition {
        use crate::domain::format_syntax::types::{FlagRecognition, FormatProperty};
        if character.0 == '!' {
            flags.space_sign = FormatProperty::Present;
            FlagRecognition::Consumed
        } else {
            FlagRecognition::Other
        }
    }
}

fn check_selected_flags() {
    let parser = ruff_literal_cformat(AlternateFlags, QuietKit);
    let FormatParseResult::Parsed(answer) = parser.parse(
        crate::domain::format_syntax::types::FormatInput("%!d"),
        FormatDialect::PercentString,
    ) else {
        panic!("selected flag grammar was bypassed");
    };
    assert_eq!(answer.fields.len(), 1);
    assert_eq!(
        crate::composition::format_syntax(crate::model_names(&QuietKit), QuietKit)
            .flag_text(answer.fields[0].flags)
            .0,
        " "
    );
}

/// Refuse the first request and return a diagnostic on retry.
#[derive(Default)]
struct RefusingGrammar(std::sync::atomic::AtomicBool);

impl super::service::ParsePercent for RefusingGrammar {
    fn parse_percent_string(
        &self,
        input: crate::domain::format_syntax::types::FormatInput<'_>,
    ) -> Result<ParsedFormat, super::types::Failure> {
        assert_eq!(input.0, "%(name)s");
        if self.0.swap(true, std::sync::atomic::Ordering::Relaxed) {
            Err(super::types::Failure::Malformed(FormatParseError {
                kind: FormatErrorKind::IncompleteFormat,
                character: None,
                index: crate::domain::format_syntax::types::FormatScalarIndex(6),
            }))
        } else {
            Err(super::types::Failure::Unavailable)
        }
    }
}

/// Confirm the adapter distinguishes a selected grammar refusal from malformed input.
fn selected_grammar() {
    let parser = super::adapter::FormatSyntaxRuffLiteralCformatAdapter::new(
        RefusingGrammar::default(),
        QuietKit,
    );
    let input = crate::domain::format_syntax::types::FormatInput("%(name)s");
    assert_eq!(
        parser.parse(input, FormatDialect::PercentString),
        FormatParseResult::Unavailable
    );
    let FormatParseResult::Malformed(retry) = parser.parse(input, FormatDialect::PercentString)
    else {
        panic!("the selected grammar must retain its state on retry");
    };
    assert_eq!(retry.kind, FormatErrorKind::IncompleteFormat);
    assert_eq!(retry.index.0, 6);
}
