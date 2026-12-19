//! What the schemas of this command accept and refuse, one row of `CASES` for each input.
use super::super::interface::ValidateArguments;
use super::ValidateSchemaError;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use clap::Parser;
use ryo_ryoql::query_tokens::types::QueryView;
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery;
use ryo_validate::inbound::use_cases::validate::types::ValidateRequest;

/// The command line, as clap reads it.
type Input = Vec<&'static str>;
/// Whether the built request equals the expected standalone `ValidateRequest`.
type Value = bool;
/// Refusal error variant.
type Failure = ValidateSchemaError;

/// Reads a command line into this command's arguments.
#[derive(clap::Parser)]
struct Line {
    /// Flattened `query validate` arguments.
    #[command(flatten)]
    arguments: ValidateArguments,
}

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("arguments_become_a_standalone_validate_request"),
        word: Word::Succeeds,
        input: || vec!["--text", "x"],
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("a_blank_value_is_refused"),
        word: Word::Refuses,
        input: || vec!["--text", " "],
        expect: Expect::Error(ValidateSchemaError::BlankText),
    },
];

fn subject(line: Input) -> Result<Value, Failure> {
    let parsed = <Line as Parser>::try_parse_from(std::iter::once("ryo").chain(line))
        .expect("the row's command line is well formed");
    let text = parsed.arguments.text;
    let built = super::request(text.clone())?;
    let expected = ValidateRequest {
        observations: Vec::new(),
        text: RyoQlQuery::try_from(QueryView::from(text.as_str())).expect("non-blank text"),
        hosted: Vec::new(),
        named: Vec::new(),
    };
    Ok(built == expected)
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
}
