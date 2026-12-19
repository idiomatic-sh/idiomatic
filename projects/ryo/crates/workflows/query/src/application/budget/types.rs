//! Closed instrumentation vocabulary for the `budget` application service.
use super::constants::{OUTCOME_EXCEEDS, OUTCOME_FITS, OUTCOME_READ_ERROR, POINT_BUDGET_CHECK};
use crate::outbound::memory::errors::MemoryError;
use crate::outbound::memory::types::MemoryBytes;
use instrumentation::{OutcomeName, PointName};
use ryo_engine::rule_budget::types::BudgetCheck;

/// Detailed reading returned by [`super::interface::BudgetServicePort`] probes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BudgetProbe {
    /// Current resident memory observed in bytes.
    pub(crate) used: MemoryBytes,
    /// Effective resident-memory cap in bytes.
    pub(crate) limit: MemoryBytes,
    /// Verdict comparing `used` against `limit`.
    pub(crate) check: BudgetCheck,
}

/// How [`super::interface::BudgetScopeServicePort::capture`] resolves a run's single ceiling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BudgetCapturePolicy {
    /// Always query the bound memory probe once for the run's ceiling (`rows` mode).
    ReadLimit,
    /// Use the fixed cap when known at construction, or query the bound memory probe once.
    Effective,
}

/// Selects how a pre-publish budget gate checks resident memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BudgetGateMode {
    /// Enforce a pre-read ceiling and record the check under `point`.
    Within {
        /// Resident-memory ceiling in bytes.
        limit: MemoryBytes,
        /// Measuring point timed around the resident-memory probe.
        point: PointName,
    },
    /// Enforce a pre-captured ceiling without opening an extra span (`query` mode).
    WithinUnmeasured {
        /// Resident-memory ceiling in bytes.
        limit: MemoryBytes,
    },
}

/// Typed failure reported by a pre-publish resident-memory gate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum BudgetGateFailure {
    /// Reading the ceiling or resident memory failed.
    Unreadable(MemoryError),
    /// Resident memory exceeded the configured budget ceiling.
    Exceeded {
        /// Observed resident bytes.
        used: MemoryBytes,
        /// Configured ceiling in bytes.
        limit: MemoryBytes,
    },
}

/// How the resident-memory cap is determined for a [`super::service::BudgetService`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BudgetLimit {
    /// Fixed resident-memory cap known at construction.
    Fixed(MemoryBytes),
    /// Resolve the cap from the bound memory probe when checked.
    Probed,
}

impl From<MemoryBytes> for BudgetLimit {
    fn from(limit: MemoryBytes) -> Self {
        Self::Fixed(limit)
    }
}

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
