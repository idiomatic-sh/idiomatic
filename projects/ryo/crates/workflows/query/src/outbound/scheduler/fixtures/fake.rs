//! Synchronous in-memory fake implementing `SchedulerOutboundPort` for application unit tests.

use super::super::interface::{SchedulerOutboundPort, WorkerOutput};
use super::super::types::{ItemIndex, OpenWorkerState, SchedulePlan, StepVerdict, WorkerOutputs};
use std::marker::PhantomData;

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;

/// Domain wrapper for contract test batch inputs and outputs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ContractItems(pub(crate) Vec<usize>);

impl WorkerOutput for ContractItems {}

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
    O: WorkerOutput,
    Open: Fn(&I) -> OpenWorkerState<S> + Send + Sync,
    Step: Fn(&I, &mut S, ItemIndex) -> StepVerdict + Send + Sync,
    Finish: Fn(S) -> O + Send + Sync,
    Panicked: Fn() -> O + Send + Sync,
{
    type Output = O;

    fn run_batch(&self, plan: SchedulePlan, input: &I) -> WorkerOutputs<Self::Output> {
        let mut state = match (self.open)(input) {
            OpenWorkerState::Ready(state) => state,
            OpenWorkerState::Panicked => return WorkerOutputs(vec![(self.panicked)()]),
        };
        for entry in plan.entries {
            if (self.step)(input, &mut state, entry.index) == StepVerdict::Failed {
                break;
            }
        }
        WorkerOutputs(vec![(self.finish)(state)])
    }
}
