//! Crate-visible factory constructing `SchedulerScopedThreadsAdapter` behind `SchedulerOutboundPort`.

use super::adapter::SchedulerScopedThreadsAdapter;
use super::settings::SchedulerScopedThreadsSettings;
use crate::outbound::scheduler::interface::{SchedulerOutboundPort, WorkerOutput};
use crate::outbound::scheduler::types::{
    BudgetLimitBytes, ItemIndex, OpenWorkerState, StepVerdict, WorkerPolicy,
};
use instrumentation::Instruments;

/// Construct a scoped-thread LPT scheduler adapter bound to policy, byte budget, callbacks, and `instruments`.
pub(crate) fn new<I, S, O, Open, Step, Finish, Panicked, K>(
    workers: WorkerPolicy,
    budget_limit: BudgetLimitBytes,
    open: Open,
    step: Step,
    finish: Finish,
    panicked: Panicked,
    instruments: K,
) -> impl SchedulerOutboundPort<I, Output = O>
where
    I: Sync,
    O: WorkerOutput,
    Open: Fn(&I) -> OpenWorkerState<S> + Send + Sync,
    Step: Fn(&I, &mut S, ItemIndex) -> StepVerdict + Send + Sync,
    Finish: Fn(S) -> O + Send + Sync,
    Panicked: Fn() -> O + Send + Sync,
    K: Instruments + Send + Sync,
{
    let settings = SchedulerScopedThreadsSettings {
        workers,
        budget_limit,
    };
    SchedulerScopedThreadsAdapter::new(settings, open, step, finish, panicked, instruments)
}
