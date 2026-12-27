//! Deadlock-free concurrent source-byte budget preventing multi-worker RSS spikes on giant files.

use std::sync::{Condvar, Mutex, PoisonError};

/// Maximum concurrent source bytes admitted across parallel workers before throttling large files.
pub(crate) const MAX_INFLIGHT_BYTES: usize = 192 * 1024 * 1024;

/// Synchronized counters tracking concurrent source bytes and waiting worker counts.
struct BudgetState {
    /// Total source bytes currently held by active worker permits.
    in_flight: usize,
    /// Number of standard-sized worker threads sleeping on the budget condition variable.
    waiters: usize,
    /// Number of oversized (`bytes > limit`) worker threads waiting for exclusive admission.
    oversized_waiters: usize,
}

/// Deadlock-free concurrent source-byte budget preventing multi-worker RSS spikes on giant files.
///
/// Whenever `in_flight == 0`, an oversized file (`bytes > limit`) is admitted exclusively without
/// deadlock, and pending oversized waiters block new smaller acquisitions so giant files cannot
/// starve or overlap with concurrent smaller files.
pub(crate) struct InFlightByteBudget {
    /// Guarded in-flight byte total and waiter counts.
    state: Mutex<BudgetState>,
    /// Condition variable notified when a permit drops while waiters are blocked.
    released: Condvar,
    /// Soft cap on concurrent in-flight source bytes across workers.
    limit: usize,
}

/// RAII permit releasing its reserved source bytes from [`InFlightByteBudget`] on drop.
pub(crate) struct InFlightBytePermit<'a> {
    /// Parent budget to release bytes back to on drop.
    budget: &'a InFlightByteBudget,
    /// Exact source byte count reserved by this permit.
    bytes: usize,
}

impl InFlightByteBudget {
    /// Create a byte budget enforcing `limit` concurrent bytes across worker threads.
    pub(crate) const fn new(limit: usize) -> Self {
        Self {
            state: Mutex::new(BudgetState {
                in_flight: 0_usize,
                waiters: 0_usize,
                oversized_waiters: 0_usize,
            }),
            released: Condvar::new(),
            limit,
        }
    }

    /// Block until this request fits within `limit` (or until `in_flight == 0` for an oversized
    /// single file requiring exclusive admission), returning an RAII release guard.
    pub(crate) fn acquire(&self, bytes: usize) -> InFlightBytePermit<'_> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let oversized = bytes > self.limit;
        if oversized {
            if state.in_flight > 0_usize {
                state.oversized_waiters = state.oversized_waiters.saturating_add(1_usize);
                state = self
                    .released
                    .wait_while(state, |guard| guard.in_flight > 0_usize)
                    .unwrap_or_else(PoisonError::into_inner);
                state.oversized_waiters = state.oversized_waiters.saturating_sub(1_usize);
            }
        } else {
            let must_wait = state.oversized_waiters > 0_usize
                || (state.in_flight > 0_usize
                    && state.in_flight.saturating_add(bytes) > self.limit);
            if must_wait {
                state.waiters = state.waiters.saturating_add(1_usize);
                state = self
                    .released
                    .wait_while(state, |guard| {
                        guard.oversized_waiters > 0_usize
                            || (guard.in_flight > 0_usize
                                && guard.in_flight.saturating_add(bytes) > self.limit)
                    })
                    .unwrap_or_else(PoisonError::into_inner);
                state.waiters = state.waiters.saturating_sub(1_usize);
            }
        }
        state.in_flight = state.in_flight.saturating_add(bytes);
        drop(state);
        InFlightBytePermit {
            budget: self,
            bytes,
        }
    }

    /// Inspect current in-flight bytes for concurrency verification in tests.
    #[cfg(test)]
    pub(crate) fn current_in_flight(&self) -> usize {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .in_flight
    }
}

impl Drop for InFlightBytePermit<'_> {
    fn drop(&mut self) {
        let has_waiters = {
            let mut state = self
                .budget
                .state
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            state.in_flight = state.in_flight.saturating_sub(self.bytes);
            state.waiters > 0_usize || state.oversized_waiters > 0_usize
        };
        if has_waiters {
            self.budget.released.notify_all();
        }
    }
}
