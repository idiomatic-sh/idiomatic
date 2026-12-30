//! Adapter-private plain data types for the scoped-threads scheduler adapter.

use super::constants::SCHEDULER_RUN_POINT;
use crate::outbound::scheduler::constants::CALLBACK_DEBUG_LABEL;
use crate::outbound::scheduler::types::{EstimatedBytes, ItemIndex};
use instrumentation::PointName;
use std::fmt::{Debug, Formatter, Result as FmtResult};
use std::sync::{Condvar, Mutex};

/// Total source bytes currently held by active worker executions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct InFlightByteTotal(pub(super) u64);

/// Number of worker threads currently sleeping on the byte-budget condition variable.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct WaiterCount(pub(super) usize);

/// Resolved concrete worker thread count bounded to `[1, entry_count]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct ActiveWorkerCount(pub(super) usize);

/// Sortable LPT schedule entry ordering largest files first with ascending index tie-breaker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ScheduleSlot {
    /// Estimated byte weight.
    pub(super) bytes: EstimatedBytes,
    /// Original batch item index.
    pub(super) index: ItemIndex,
}

/// Synchronized counters tracking concurrent source bytes and waiting worker counts.
#[derive(Debug)]
pub(super) struct BudgetCounters {
    /// Total source bytes currently held by active worker executions.
    pub(super) in_flight: InFlightByteTotal,
    /// Standard-sized worker threads sleeping on the budget condition variable.
    pub(super) waiters: WaiterCount,
    /// Oversized (`bytes > limit`) worker threads waiting for exclusive admission.
    pub(super) oversized_waiters: WaiterCount,
}

/// Bounded in-flight byte-budget gate (`IN_FLIGHT_BUDGET_GATE` = 1) guarding concurrent workers.
#[derive(Debug)]
pub(super) struct InFlightBudgetGate {
    /// Guarded in-flight byte total and waiter counts.
    pub(super) state: Mutex<BudgetCounters>,
    /// Condition variable notified when bytes are released while waiters are blocked.
    pub(super) released: Condvar,
}

/// Opaque `Debug` wrapper around a worker lifecycle closure held on `SchedulerScopedThreadsAdapter`.
pub(super) struct DebugCallback<F>(pub(super) F);

impl<F> Debug for DebugCallback<F> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(CALLBACK_DEBUG_LABEL).finish_non_exhaustive()
    }
}

/// Closed instrumentation point vocabulary for the scoped-threads scheduler adapter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SchedulerPoint {
    /// Executing one LPT-scheduled worker batch.
    RunBatch,
}

impl From<SchedulerPoint> for PointName {
    fn from(point: SchedulerPoint) -> Self {
        match point {
            SchedulerPoint::RunBatch => {
                instrumentation::point_literal(SCHEDULER_RUN_POINT.as_bytes())
            }
        }
    }
}
