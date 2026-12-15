//! Closed instrumentation vocabulary for the `budget` application service.
use super::constants::{OUTCOME_EXCEEDS, OUTCOME_FITS, OUTCOME_READ_ERROR, POINT_BUDGET_CHECK};
use instrumentation::{OutcomeName, PointName};

/// Measuring points recorded by [`super::service::BudgetService`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum BudgetPoint {
    /// One `RuleBudgetServicePort::check` probe.
    Check,
}

impl From<BudgetPoint> for PointName {
    fn from(value: BudgetPoint) -> Self {
        match value {
            BudgetPoint::Check => const { instrumentation::point_literal(POINT_BUDGET_CHECK) },
        }
    }
}

/// Outcomes recorded at [`BudgetPoint::Check`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum BudgetOutcome {
    /// Process resident memory fits within the budget.
    Fits,
    /// Process resident memory exceeds the budget.
    Exceeds,
    /// Reading resident memory failed.
    ReadError,
}

impl From<BudgetOutcome> for OutcomeName {
    fn from(value: BudgetOutcome) -> Self {
        match value {
            BudgetOutcome::Fits => const { instrumentation::outcome_literal(OUTCOME_FITS) },
            BudgetOutcome::Exceeds => const { instrumentation::outcome_literal(OUTCOME_EXCEEDS) },
            BudgetOutcome::ReadError => {
                const { instrumentation::outcome_literal(OUTCOME_READ_ERROR) }
            }
        }
    }
}
