//! Shared contract cases for `QueryUseCase`.

use super::super::errors::QueryError;
use super::super::interface::QueryUseCase;
use super::super::types::{QueryReport, QueryRequest};
use super::{empty_request, expected_quiet_report, quiet_request};
use crate::cases::{Case, CaseName, Expect, Word};

/// Contract rows proving batch evaluation and empty-batch refusal.
pub(crate) const CASES: &[Case<QueryRequest, QueryReport, QueryError>] = &[
    Case {
        name: CaseName("evaluates_batch_and_skips_rejected_files"),
        word: Word::Succeeds,
        input: quiet_request,
        expect: Expect::Value(expected_quiet_report),
    },
    Case {
        name: CaseName("refuses_empty_file_batch"),
        word: Word::Refuses,
        input: empty_request,
        expect: Expect::Error(empty_files_error),
    },
];

/// Expected refusal when no files are supplied.
fn empty_files_error() -> QueryError {
    QueryError::EmptyFiles
}

/// Exercise `QueryUseCase::query` through the public contract.
pub(crate) fn check(
    subject: &mut impl QueryUseCase,
    request: QueryRequest,
) -> Result<QueryReport, QueryError> {
    subject.query(request)
}
