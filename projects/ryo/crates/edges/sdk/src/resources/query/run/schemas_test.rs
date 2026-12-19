//! Schema tests for `query run`.
use super::super::super::validate::types::QueryTextSchema;
use super::super::types::CheckedRunRequest;
use super::super::types::{RowLimit, RunRequest};
use super::{RunRequestSchema, RunRequestSchemaError};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::query::types::RyoQlQuery;
use std::path::PathBuf;

/// Input type alias matching the `schemas-test` template.
type Input = RunRequest;
/// Output value type alias matching the `schemas-test` template.
type Value = usize;
/// Failure type alias matching the `schemas-test` template.
type Failure = RunRequestSchemaError;

/// Rows testing `RunRequestSchema` acceptance and refusal.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("accepts a run request with one query"),
        word: Word::Succeeds,
        input: || {
            RunRequest {
                root: PathBuf::from("."),
                queries: vec![
                    RyoQlQuery::try_from(QueryTextSchema::from(String::from(
                        "let f = select path from \"filesystem.file\";\nemit f subject \"path\" key(\"path\");",
                    )))
                    .expect("valid query"),
                ],
                limit: RowLimit::default(),
            }
        },
        expect: Expect::Value(1_usize),
    },
    Case {
        name: CaseName("refuses a run request with no queries"),
        word: Word::Refuses,
        input: || RunRequest {
            root: PathBuf::from("."),
            queries: Vec::new(),
            limit: RowLimit::default(),
        },
        expect: Expect::Error(RunRequestSchemaError::EmptyQueries),
    },
];

/// Converts one run request through the schema.
fn subject(request: RunRequest) -> Result<usize, RunRequestSchemaError> {
    let checked = CheckedRunRequest::try_from(RunRequestSchema { request })?.0;
    Ok(checked.queries.len())
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
}
