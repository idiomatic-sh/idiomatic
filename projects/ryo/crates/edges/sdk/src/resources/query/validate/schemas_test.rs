//! Schema tests for `query validate`.
use super::{ValidateRequestSchema, ValidateRequestSchemaError};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use ryo_ryoql::{QueryText, RyoQlQuery};
use ryo_validate::inbound::use_cases::validate::types::ValidateRequest;

/// Input type alias matching the `schemas-test` template.
type Input = ValidateRequest;
/// Output value type alias matching the `schemas-test` template.
type Value = bool;
/// Failure type alias matching the `schemas-test` template.
type Failure = ValidateRequestSchemaError;

/// Rows testing validation request schema acceptance.
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("accepts a non-blank validation request"),
    word: Word::Succeeds,
    input: || ValidateRequest {
        text: RyoQlQuery::try_from(QueryText::from(String::from(
            "let f = select path from \"filesystem.file\";\nemit f subject \"path\" key(\"path\");",
        )))
        .expect("valid query"),
        hosted: Vec::new(),
        observations: Vec::new(),
        named: Vec::new(),
    },
    expect: Expect::Value(true),
}];

/// Converts one validation request through the schema.
fn subject(request: ValidateRequest) -> Result<bool, ValidateRequestSchemaError> {
    let checked = ValidateRequest::try_from(ValidateRequestSchema { request })?;
    Ok(!checked.hosted.is_empty() || checked.observations.is_empty())
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}
