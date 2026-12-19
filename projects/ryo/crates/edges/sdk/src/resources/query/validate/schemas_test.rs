//! Schema tests for `query validate`.
use super::super::types::CheckedValidateRequest;
use super::super::types::{QueryTextSchema, ValidateRequest};
use super::{ValidateRequestSchema, ValidateRequestSchemaError};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::query::types::RyoQlQuery;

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
        text: RyoQlQuery::try_from(QueryTextSchema::from(String::from(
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
    let checked = CheckedValidateRequest::try_from(ValidateRequestSchema { request })?.0;
    Ok(!checked.hosted.is_empty() || checked.observations.is_empty())
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}
