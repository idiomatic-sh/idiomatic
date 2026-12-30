//! Synchronous in-memory fake implementing `SchedulerOutboundPort` for application unit tests.

use super::super::interface::SchedulerOutboundPort;
use super::super::types::{ItemIndex, OpenWorkerState, SchedulePlan, StepVerdict};
use std::marker::PhantomData;

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;

/// Deterministic single-threaded fake implementing `SchedulerOutboundPort`.
pub(crate) struct SchedulerFake<I, S, O, Open, Step, Finish, Panicked> {
    /// Worker state initializer callback.
    open: Open,
    /// Per-item worker step callback.
    step: Step,
    /// Worker output finalizer callback.
    finish: Finish,
    /// Fallback output constructor on panic.
    panicked: Panicked,
    /// Type anchor tying `I`, `S`, and `O`.
    marker: PhantomData<fn(&I, S) -> O>,
}

impl<I, S, O, Open, Step, Finish, Panicked> SchedulerFake<I, S, O, Open, Step, Finish, Panicked> {
    /// Construct a deterministic single-threaded scheduler fake.
    pub(crate) const fn new(open: Open, step: Step, finish: Finish, panicked: Panicked) -> Self {
        Self {
            open,
            step,
            finish,
            panicked,
            marker: PhantomData,
        }
    }
}

impl<I, S, O, Open, Step, Finish, Panicked> SchedulerOutboundPort<I>
    for SchedulerFake<I, S, O, Open, Step, Finish, Panicked>
where
    Open: Fn(&I) -> OpenWorkerState<S> + Send + Sync,
    Step: Fn(&I, &mut S, ItemIndex) -> StepVerdict + Send + Sync,
    Finish: Fn(S) -> O + Send + Sync,
    Panicked: Fn() -> O + Send + Sync,
{
    type Output = O;

    fn run_batch(&self, plan: SchedulePlan, input: &I) -> Vec<Self::Output> {
        let mut state = match (self.open)(input) {
            OpenWorkerState::Ready(state) => state,
            OpenWorkerState::Panicked => return vec![(self.panicked)()],
        };
        for entry in plan.entries {
            if (self.step)(input, &mut state, entry.index) == StepVerdict::Failed {
                break;
            }
        }
        vec![(self.finish)(state)]
    }
}
