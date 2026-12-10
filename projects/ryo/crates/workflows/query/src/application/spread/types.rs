//! Closed instrumentation vocabulary for the `spread` application service.

use super::constants::{
    COUNT_SHARDS_IN, OUTCOME_COMPLETED, OUTCOME_EMPTY, OUTCOME_FAILED, POINT_SPREAD_CROSS_FILE,
};
use instrumentation::{
    CountName, OutcomeName, PointName, count_literal, outcome_literal, point_literal,
};

/// Measuring points recorded by [`super::service::SchedulerCrossFileSpread`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum SpreadPoint {
    /// One `CrossFileSpread::spread` invocation.
    CrossFile,
}

impl From<SpreadPoint> for PointName {
    fn from(value: SpreadPoint) -> Self {
        match value {
            SpreadPoint::CrossFile => const { point_literal(POINT_SPREAD_CROSS_FILE) },
        }
    }
}

/// Count names recorded by [`super::service::SchedulerCrossFileSpread`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum SpreadCount {
    /// Number of cross-file shards dispatched.
    ShardsIn,
}

impl From<SpreadCount> for CountName {
    fn from(value: SpreadCount) -> Self {
        match value {
            SpreadCount::ShardsIn => const { count_literal(COUNT_SHARDS_IN) },
        }
    }
}

/// Outcomes recorded at [`SpreadPoint::CrossFile`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum SpreadOutcome {
    /// All shards completed and merged cleanly.
    Completed,
    /// No groups required cross-file execution.
    Empty,
    /// Scheduler dispatch or a shard failed.
    Failed,
}

impl From<SpreadOutcome> for OutcomeName {
    fn from(value: SpreadOutcome) -> Self {
        match value {
            SpreadOutcome::Completed => const { outcome_literal(OUTCOME_COMPLETED) },
            SpreadOutcome::Empty => const { outcome_literal(OUTCOME_EMPTY) },
            SpreadOutcome::Failed => const { outcome_literal(OUTCOME_FAILED) },
        }
    }
}
