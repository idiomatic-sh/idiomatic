//! Regression cases for ruff literal cformat bindings.
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::format_syntax::types::FlagSpelling;
use crate::fixtures::contract::QuietKit;
use crate::outbound::format_syntax::factory::ruff_literal_cformat;
use crate::outbound::format_syntax::fixtures::contract::check;

use crate::domain::format_syntax::types::{
    FormatArgument, FormatDialect, FormatErrorKind, FormatParseError, FormatParseResult,
    FormatQuantityMode, FormatSummary, ParsedFormat,
};
use crate::outbound::format_syntax::interface::FormatSyntaxPort as _;

/// The characters after a `%`, fed to the flag grammar in order.
type Input = &'static str;
/// How many characters the grammar consumed as flags, and the canonical spelling of the flags it kept.
type Value = (usize, &'static str);
/// Reading flags is never refused.
type Failure = ();

/// The rows of this concept's cases.
const FLAG_CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("no_flag_consumes_nothing"),
        word: Word::Succeeds,
        input: || "d",
        expect: Expect::Value((0, "")),
    },
    Case {
        name: CaseName("flags_are_spelled_in_ascii_order"),
        word: Word::Succeeds,
        input: || "0-+ #d",
        expect: Expect::Value((5, " #+-0")),
    },
    Case {
        name: CaseName("a_repeated_flag_is_kept_once"),
        word: Word::Succeeds,
        input: || "++-d",
        expect: Expect::Value((3, "+-")),
    },
    Case {
        name: CaseName("the_first_non_flag_stops_the_flags"),
        word: Word::Succeeds,
        input: || "#5-d",
        expect: Expect::Value((1, "#")),
    },
];

fn flag_run(input: Input) -> Value {
    use super::service::{ParsePercent as _, cursor, peek};
    use super::types::PercentGrammar;
    use crate::domain::format_syntax::types::FormatInput;
    let mut cursor = cursor(FormatInput(input));
    let flags = PercentGrammar {
        instruments: &QuietKit,
    }
    .flags(&mut cursor);
    let next = peek(&mut cursor).expect("each case includes a non-flag");
    (next.index.0, FlagSpelling::from(flags).0)
}

fn parsed(source: &str) -> ParsedFormat {
    match ruff_literal_cformat(QuietKit).parse(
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
        ruff_literal_cformat(QuietKit).parse(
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
        ruff_literal_cformat(QuietKit).parse(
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
        ruff_literal_cformat(QuietKit).parse(
            crate::domain::format_syntax::types::FormatInput("%(name"),
            FormatDialect::PercentString
        ),
        FormatParseResult::Malformed(FormatParseError {
            kind: FormatErrorKind::UnmatchedKeyParentheses,
            ..
        })
    ));
    assert!(matches!(
        ruff_literal_cformat(QuietKit).parse(
            crate::domain::format_syntax::types::FormatInput("%999999999999999999999s"),
            FormatDialect::PercentString
        ),
        FormatParseResult::Malformed(FormatParseError {
            kind: FormatErrorKind::WidthOrPrecisionTooLarge,
            ..
        })
    ));
    assert_eq!(
        ruff_literal_cformat(QuietKit).parse(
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
        ruff_literal_cformat(QuietKit).parse(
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
    let starred = parsed("%+*s");
    assert_eq!(FlagSpelling::from(starred.fields[0].flags).0, "+");
    assert_eq!(starred.fields[0].width, FormatQuantityMode::Star);
    assert_eq!(starred.fields[0].conversion.0, 's');
    let plain = parsed("%s");
    assert_eq!(FlagSpelling::from(plain.fields[0].flags).0, "");
    let combined = parsed("%0- +#10r");
    assert_eq!(FlagSpelling::from(combined.fields[0].flags).0, " #+-0");
    assert_eq!(combined.fields[0].width, FormatQuantityMode::Fixed);
    assert_eq!(combined.fields[0].precision, FormatQuantityMode::None);
    let repeated = parsed("%##00--++  r");
    assert_eq!(repeated.fields[0].flags, combined.fields[0].flags);
    assert_eq!(repeated.fields[0].width, FormatQuantityMode::None);
    let zero = parsed("%0s");
    assert_eq!(FlagSpelling::from(zero.fields[0].flags).0, "0");
    assert_eq!(zero.fields[0].width, FormatQuantityMode::None);
    assert_eq!(parsed("%%").fields.len(), 0_usize);
}

/// Which of the file's cases a row runs.
#[derive(Clone, Copy, Debug)]
enum Body {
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
    check(&ruff_literal_cformat(QuietKit));
    run(FLAG_CASES, Word::Succeeds, |input| Ok(flag_run(input)));
    run(CASES, Word::Succeeds, |given| {
        body(given);
        Ok(())
    });
}
