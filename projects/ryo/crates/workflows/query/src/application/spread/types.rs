//! Closed instrumentation vocabulary for the `spread` application service.
use super::constants::{
    COUNT_SHARDS_IN, OUTCOME_COMPLETED, OUTCOME_EMPTY, OUTCOME_FAILED, POINT_SPREAD_CROSS_FILE,
};
use instrumentation::{CountName, OutcomeName, PointName};
use ryo_engine::cross_file::types::ShardCount;

/// Optional upper bound capping cross-file shard fan-out independently of per-file scan workers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ShardCap {
    /// Allow up to the scheduler's full worker width (bounded by `MAX_CROSS_FILE_SHARDS`).
    #[default]
    Unlimited,
    /// Cap cross-file shard fan-out to at most this many concurrent shards (`>= 1`).
    Max(ShardCount),
}

/// Measuring points recorded by the spread service.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum SpreadPoint {
    /// One `CrossFileSpread::spread` invocation.
    CrossFile,
}

impl From<SpreadPoint> for PointName {
    fn from(value: SpreadPoint) -> Self {
        match value {
            SpreadPoint::CrossFile => {
                const { instrumentation::point_literal(POINT_SPREAD_CROSS_FILE) }
            }
        }
    }
}

/// Count names recorded by the spread service.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum SpreadCount {
    /// Number of cross-file shards dispatched.
    ShardsIn,
}

impl From<SpreadCount> for CountName {
    fn from(value: SpreadCount) -> Self {
        match value {
            SpreadCount::ShardsIn => const { instrumentation::count_literal(COUNT_SHARDS_IN) },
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
            SpreadOutcome::Completed => {
                const { instrumentation::outcome_literal(OUTCOME_COMPLETED) }
            }
            SpreadOutcome::Empty => const { instrumentation::outcome_literal(OUTCOME_EMPTY) },
            SpreadOutcome::Failed => const { instrumentation::outcome_literal(OUTCOME_FAILED) },
        }
    }
}
