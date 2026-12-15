//! Percent grammar cases on decoded strings.
use super::interface::PercentGrammarServicePort;
use super::types::{Cursor, Failure as ParseFailure, FlagRun};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::format_syntax::types::{
    FlagSpelling, FormatArgument, FormatCharacter, FormatErrorKind, FormatFieldOrdinal,
    FormatFieldValue, FormatFlags, FormatInput, FormatParseError, FormatQuantityMode,
    FormatScalarIndex, FormatSummary, ParsedFormat, PositionalConsumption,
};
use crate::fixtures::contract::QuietKit;

fn check(service: &impl PercentGrammarServicePort) {
    assert_eq!(
        service.parse_percent_string(FormatInput("%s")),
        Ok(ParsedFormat {
            fields: vec![FormatFieldValue {
                ordinal: FormatFieldOrdinal(0),
                argument: FormatArgument::Positional,
                conversion: FormatCharacter('s'),
                width: FormatQuantityMode::None,
                precision: FormatQuantityMode::None,
                flags: FormatFlags::default()
            }],
            summary: FormatSummary {
                positional_consumption: PositionalConsumption(1),
                ..FormatSummary::default()
            }
        })
    );
    assert_eq!(
        service.parse_percent_string(FormatInput("é%")),
        Err(Failure::Malformed(FormatParseError {
            kind: FormatErrorKind::IncompleteFormat,
            character: None,
            index: FormatScalarIndex(2)
        }))
    );
}

type Input = FormatInput<'static>;
type Value = PositionalConsumption;
type Failure = ParseFailure;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("escaped percent consumes nothing and both stars consume arguments"),
        word: Word::Succeeds,
        input: || FormatInput("%% %*.*s"),
        expect: Expect::Value(PositionalConsumption(3)),
    },
    Case {
        name: CaseName("an unsupported conversion reports its scalar index"),
        word: Word::Refuses,
        input: || FormatInput("é%n"),
        expect: Expect::Error(Failure::Malformed(FormatParseError {
            kind: FormatErrorKind::UnsupportedFormatCharacter,
            character: Some(FormatCharacter('n')),
            index: FormatScalarIndex(2),
        })),
    },
];

fn subject(input: Input) -> Result<Value, Failure> {
    super::factory::new(QuietKit)
        .parse_percent_string(input)
        .map(|result| result.summary.positional_consumption)
}

#[test]
fn succeeds() {
    check(&super::factory::new(QuietKit));
    cases::run(CASES, Word::Succeeds, subject);
    cases::run(FLAG_CASES, Word::Succeeds, |input| Ok(flag_run(input)));
}

#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
}

/// The characters after a `%`, fed to the flag grammar in order.
type FlagInput = &'static str;
/// How many characters the grammar consumed as flags, and the canonical spelling of the flags it kept.
type FlagValue = (usize, &'static str);
/// Reading flags is never refused.
type FlagFailure = ();

/// The rows of this concept's cases.
const FLAG_CASES: &[Case<FlagInput, FlagValue, FlagFailure>] = &[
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

fn flag_run(input: FlagInput) -> FlagValue {
    let mut cursor = Cursor {
        characters: input.chars().enumerate(),
        peeked: None,
    };
    let flags: FormatFlags = FlagRun(&mut cursor).collect();
    let next = cursor.peeked.expect("each case includes a non-flag");
    (next.index.0, FlagSpelling::from(flags).0)
}
