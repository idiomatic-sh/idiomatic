//! Closed instrumentation vocabulary for the `query` use case boundary.

use super::constants::{OUTCOME_COMPLETED, POINT_QUERY_CALL};
use instrumentation::{OutcomeName, PointName, outcome_literal, point_literal};

/// Measuring points recorded directly at the `query` use-case boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum QueryUseCasePoint {
    /// Entry/exit around `QueryUseCase::query`.
    Call,
}

impl From<QueryUseCasePoint> for PointName {
    fn from(value: QueryUseCasePoint) -> Self {
        match value {
            QueryUseCasePoint::Call => const { point_literal(POINT_QUERY_CALL) },
        }
    }
}

/// Outcomes recorded at [`QueryUseCasePoint::Call`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum QueryUseCaseOutcome {
    /// Batch completed and returned ordered slot answers.
    Completed,
}

impl From<QueryUseCaseOutcome> for OutcomeName {
    fn from(value: QueryUseCaseOutcome) -> Self {
        match value {
            QueryUseCaseOutcome::Completed => const { outcome_literal(OUTCOME_COMPLETED) },
        }
    }
}
