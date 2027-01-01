//! LPT schedule ordering and active batch work-stealing synchronization cursor.

use super::types::{ActiveWorkerCount, InFlightBudgetGate, ScheduleSlot};
use crate::outbound::scheduler::constants::{LARGE_FILE_BYTES, SMALL_CHUNK_FILES};
use crate::outbound::scheduler::types::{
    BudgetLimitBytes, EstimatedBytes, ItemIndex, OpenWorkerState, SchedulePlan, StepVerdict,
};
use std::panic::{self, AssertUnwindSafe};
use std::sync::PoisonError;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Count of scheduled items in one submitted batch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct BatchEntryCount(pub(super) usize);

/// Whether a claimed schedule item should execute or skip past an earlier fatal failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SlotStatus {
    /// No earlier index has failed fatally; evaluate this item.
    Active,
    /// An earlier index already failed fatally; skip this item.
    PastFailure,
}

/// Outcome of draining one claimed slice while threading worker state by value.
enum WorkerProgress<S> {
    /// Slice completed cleanly with updated worker state.
    Continue(S),
    /// One item panicked; worker aborts immediately.
    Panicked,
}

/// Owned LPT-ordered schedule vector sorting largest files first when running in parallel.
pub(super) struct ScheduleOrder {
    /// Ordered slots stolen by worker threads.
    pub(super) slots: Vec<ScheduleSlot>,
}

impl ScheduleOrder {
    /// Build a schedule order from `plan`, sorting largest-first when running in parallel.
    pub(super) fn from_plan(plan: SchedulePlan, worker_count: ActiveWorkerCount) -> Self {
        let mut slots: Vec<ScheduleSlot> = plan
            .entries
            .into_iter()
            .map(|entry| ScheduleSlot {
                bytes: entry.estimated_bytes,
                index: entry.index,
            })
            .collect();
        if worker_count.0 > 1_usize {
            slots.sort_unstable_by(|lhs, rhs| {
                rhs.bytes
                    .0
                    .cmp(&lhs.bytes.0)
                    .then_with(|| lhs.index.0.cmp(&rhs.index.0))
            });
        }
        Self { slots }
    }
}

/// Shared synchronization state and worker callbacks for one active scheduled batch run.
pub(super) struct ActiveBatchRun<'a, Open, Step, Finish, Panicked> {
    /// LPT-ordered schedule slots.
    order: &'a [ScheduleSlot],
    /// Next slot cursor stolen atomically by workers.
    cursor: AtomicUsize,
    /// Lowest original item index known to have failed fatally across all workers.
    earliest_err: AtomicUsize,
    /// Shared in-flight byte budget gate owned by the scheduler adapter.
    budget: &'a InFlightBudgetGate,
    /// Configured byte budget cap.
    limit: BudgetLimitBytes,
    /// Borrowed worker state initializer callback.
    open: &'a Open,
    /// Borrowed per-item worker step callback.
    step: &'a Step,
    /// Borrowed worker output finalizer callback.
    finish: &'a Finish,
    /// Borrowed panicked-worker fallback callback.
    panicked: &'a Panicked,
}

impl<'a, Open, Step, Finish, Panicked> ActiveBatchRun<'a, Open, Step, Finish, Panicked> {
    /// Construct a fresh synchronization state for `order` guarded by `budget`, `limit`, and callbacks.
    pub(super) const fn new(
        order: &'a [ScheduleSlot],
        budget: &'a InFlightBudgetGate,
        limit: BudgetLimitBytes,
        open: &'a Open,
        step: &'a Step,
        finish: &'a Finish,
        panicked: &'a Panicked,
    ) -> Self {
        Self {
            order,
            cursor: AtomicUsize::new(0_usize),
            earliest_err: AtomicUsize::new(usize::MAX),
            budget,
            limit,
            open,
            step,
            finish,
            panicked,
        }
    }

    /// Classify whether `index` has already been superseded by an earlier fatal failure.
    fn slot_status(&self, index: ItemIndex) -> SlotStatus {
        if index.0 >= self.earliest_err.load(Ordering::Relaxed) {
            SlotStatus::PastFailure
        } else {
            SlotStatus::Active
        }
    }

    /// Record a fatal item failure at `index`, updating the earliest-failure watermark.
    fn record_failure(&self, index: ItemIndex) {
        let prev = self.earliest_err.fetch_min(index.0, Ordering::Relaxed);
        if prev > index.0 {
            // Updated shared earliest-failure watermark.
        }
    }

    /// Block until `bytes` fits within `self.limit` (or exclusively if oversized).
    fn acquire_budget(&self, bytes: EstimatedBytes) {
        let mut guard = self
            .budget
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let requested = bytes.0;
        if requested > self.limit.0 {
            if guard.in_flight.0 > 0_u64 {
                guard.oversized_waiters.0 = guard.oversized_waiters.0.saturating_add(1_usize);
                guard = self
                    .budget
                    .released
                    .wait_while(guard, |st| st.in_flight.0 > 0_u64)
                    .unwrap_or_else(PoisonError::into_inner);
                guard.oversized_waiters.0 = guard.oversized_waiters.0.saturating_sub(1_usize);
            }
        } else {
            let must_wait = guard.oversized_waiters.0 > 0_usize
                || (guard.in_flight.0 > 0_u64
                    && guard.in_flight.0.saturating_add(requested) > self.limit.0);
            if must_wait {
                guard.waiters.0 = guard.waiters.0.saturating_add(1_usize);
                guard = self
                    .budget
                    .released
                    .wait_while(guard, |st| {
                        st.oversized_waiters.0 > 0_usize
                            || (st.in_flight.0 > 0_u64
                                && st.in_flight.0.saturating_add(requested) > self.limit.0)
                    })
                    .unwrap_or_else(PoisonError::into_inner);
                guard.waiters.0 = guard.waiters.0.saturating_sub(1_usize);
            }
        }
        guard.in_flight.0 = guard.in_flight.0.saturating_add(requested);
    }

    /// Release previously acquired `bytes` and wake blocked workers if any are waiting.
    fn release_budget(&self, bytes: EstimatedBytes) {
        let has_waiters = {
            let mut guard = self
                .budget
                .state
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            guard.in_flight.0 = guard.in_flight.0.saturating_sub(bytes.0);
            guard.waiters.0 > 0_usize || guard.oversized_waiters.0 > 0_usize
        };
        if has_waiters {
            self.budget.released.notify_all();
        }
    }

    /// Claim the next LPT chunk of schedule slots, returning an empty slice when exhausted.
    fn claim_next_slice(&self) -> &[ScheduleSlot] {
        let total = self.order.len();
        let start = self.cursor.load(Ordering::Relaxed);
        let Some(first) = self.order.get(start) else {
            return &[];
        };
        let step = if first.bytes.0 >= LARGE_FILE_BYTES {
            1_usize
        } else {
            SMALL_CHUNK_FILES
        };
        let lo = self.cursor.fetch_add(step, Ordering::Relaxed);
        if lo >= total {
            return &[];
        }
        let hi = lo.saturating_add(step).min(total);
        match self.order.get(lo..hi) {
            Some(slice) => slice,
            None => &[],
        }
    }

    /// Drain one claimed slice of slots sequentially under the concurrent byte budget.
    fn drain_slice<I, S>(
        &self,
        input: &I,
        mut state: S,
        slice: &[ScheduleSlot],
    ) -> WorkerProgress<S>
    where
        Step: Fn(&I, &mut S, ItemIndex) -> StepVerdict + Send + Sync,
    {
        for slot in slice {
            if self.slot_status(slot.index) == SlotStatus::PastFailure {
                continue;
            }
            self.acquire_budget(slot.bytes);
            let step = panic::catch_unwind(AssertUnwindSafe(|| {
                (self.step)(input, &mut state, slot.index)
            }));
            self.release_budget(slot.bytes);
            match step {
                Ok(StepVerdict::Continue) => {}
                Ok(StepVerdict::Failed) => self.record_failure(slot.index),
                Err(_) => {
                    self.record_failure(slot.index);
                    return WorkerProgress::Panicked;
                }
            }
        }
        WorkerProgress::Continue(state)
    }

    /// Run one worker thread's full initialize -> LPT steal -> finish lifecycle.
    pub(super) fn run_worker<I, S, O>(&self, input: &I) -> O
    where
        Open: Fn(&I) -> OpenWorkerState<S> + Send + Sync,
        Step: Fn(&I, &mut S, ItemIndex) -> StepVerdict + Send + Sync,
        Finish: Fn(S) -> O + Send + Sync,
        Panicked: Fn() -> O + Send + Sync,
    {
        let opened = panic::catch_unwind(AssertUnwindSafe(|| (self.open)(input)))
            .unwrap_or(OpenWorkerState::Panicked);
        let mut state = match opened {
            OpenWorkerState::Ready(state) => state,
            OpenWorkerState::Panicked => return (self.panicked)(),
        };
        loop {
            let slice = self.claim_next_slice();
            if slice.is_empty() {
                break;
            }
            match self.drain_slice(input, state, slice) {
                WorkerProgress::Continue(next) => state = next,
                WorkerProgress::Panicked => return (self.panicked)(),
            }
        }
        (self.finish)(state)
    }
}
