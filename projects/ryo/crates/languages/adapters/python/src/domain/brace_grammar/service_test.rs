//! Brace grammar cases on decoded strings.
use super::interface::BraceGrammarServicePort;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::format_syntax::types::{FormatFieldOrdinal, FormatInput};
use crate::domain::raw_format::types::{
    BraceFieldContext, BraceFieldCount, BraceFormatError, BraceFormatField, BraceSelector,
    BraceSelectorText, ParsedBraceFormat,
};
use crate::fixtures::contract::QuietKit;

fn check(service: &impl BraceGrammarServicePort) {
    assert_eq!(
        service.parse_braces(FormatInput("{name}")),
        Ok(ParsedBraceFormat {
            fields: vec![BraceFormatField {
                ordinal: FormatFieldOrdinal(0),
                context: BraceFieldContext::Literal,
                selector: BraceSelector::Keyword(BraceSelectorText("name".to_owned())),
                selector_text: BraceSelectorText("name".to_owned()),
                format_spec: None,
                conversion: None
            }],
            automatic_count: BraceFieldCount(0),
            indexed_count: BraceFieldCount(0),
            keyword_count: BraceFieldCount(1),
            nested_field_count: BraceFieldCount(0)
        })
    );
    assert_eq!(
        service.parse_braces(FormatInput("{x")),
        Err(BraceFormatError::UnmatchedBracket)
    );
}

type Input = FormatInput<'static>;
type Value = BraceFieldCount;
type Failure = BraceFormatError;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a nested field counts as a second keyword"),
        word: Word::Succeeds,
        input: || FormatInput("{{}} {name:{width}}"),
        expect: Expect::Value(BraceFieldCount(2)),
    },
    Case {
        name: CaseName("a lone closing brace lacks its opening brace"),
        word: Word::Refuses,
        input: || FormatInput("x}"),
        expect: Expect::Error(BraceFormatError::MissingStartBracket),
    },
];

fn subject(input: Input) -> Result<Value, Failure> {
    super::factory::new(QuietKit)
        .parse_braces(input)
        .map(|result| result.keyword_count)
}

#[test]
fn succeeds() {
    check(&super::factory::new(QuietKit));
    cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
}
