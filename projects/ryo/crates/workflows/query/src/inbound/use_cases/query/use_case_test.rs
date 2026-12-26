//! Unit tests for `QueryUseCaseImpl`.

use super::errors::QueryError;
use super::fixtures::{self, FailingEngine};
use super::fixtures::contract::{self, CASES};
use super::types::{QueryReport, QueryRequest};
use crate::cases::{self, Case, CaseName, Expect, Word};
use instrumentation::Off;
use ryo_language::connection::errors::WalkError;

/// Failure rows verifying dependency walk-error propagation.
const FAIL_CASES: &[Case<QueryRequest, QueryReport, QueryError>] = &[Case {
    name: CaseName("fails_when_engine_reports_library_error"),
    word: Word::Fails,
    input: fixtures::quiet_request,
    expect: Expect::Error(walk_library_error),
}];

/// Expected error when the execution engine fails with a parser library error.
fn walk_library_error() -> QueryError {
    QueryError::Walk(WalkError::Library)
}

/// Run one batch query request through the composed workflow and shared contract checker.
fn subject(request: QueryRequest) -> Result<QueryReport, QueryError> {
    let mut operation = crate::factory::new(fixtures::stub_engine(), Off);
    contract::check(&mut operation, request)
}

/// Run one batch query request against a failing execution engine.
fn failing_subject(request: QueryRequest) -> Result<QueryReport, QueryError> {
    let mut operation = super::factory::new(FailingEngine, Off);
    contract::check(&mut operation, request)
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
    let empty = subject(fixtures::empty_request());
    assert!(matches!(empty, Err(QueryError::EmptyFiles)));
}

#[test]
fn fails() {
    cases::run(FAIL_CASES, Word::Fails, failing_subject);
    let failed = failing_subject(fixtures::quiet_request());
    assert!(matches!(failed, Err(QueryError::Walk(WalkError::Library))));
}
