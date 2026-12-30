//! Scoped-thread LPT work-stealing scheduler adapter implementing `SchedulerOutboundPort`.

use super::connection::{ActiveBatchRun, BatchEntryCount, ScheduleOrder};
use super::constants::IN_FLIGHT_BUDGET_GATE;
use super::settings::SchedulerScopedThreadsSettings;
use super::types::{
    ActiveWorkerCount, BudgetCounters, DebugCallback, InFlightBudgetGate, InFlightByteTotal,
    SchedulerPoint, WaiterCount,
};
use crate::outbound::scheduler::constants::WORKER_STACK_BYTES;
use crate::outbound::scheduler::interface::{SchedulerOutboundPort, WorkerOutput};
use crate::outbound::scheduler::types::{
    ItemIndex, OpenWorkerState, SchedulePlan, StepVerdict, WorkerOutputs, WorkerPolicy,
};
use instrumentation::{Instruments, PointName};
use std::marker::PhantomData;
use std::sync::{Condvar, Mutex};
use std::thread::{self, Builder};

const _: () = assert!(IN_FLIGHT_BUDGET_GATE == 1);

/// Scoped-thread LPT scheduler adapter implementing `SchedulerOutboundPort`.
#[derive(Debug)]
pub(super) struct SchedulerScopedThreadsAdapter<I, S, O, Open, Step, Finish, Panicked, K> {
    /// Concurrency and byte-budget settings bound at construction.
    settings: SchedulerScopedThreadsSettings,
    /// Bounded in-flight byte-budget gate (`IN_FLIGHT_BUDGET_GATE`).
    budget: InFlightBudgetGate,
    /// Worker state initializer callback bound at construction.
    open: DebugCallback<Open>,
    /// Per-item worker step callback bound at construction.
    step: DebugCallback<Step>,
    /// Worker output finalizer callback bound at construction.
    finish: DebugCallback<Finish>,
    /// Fallback output constructor for panicked worker threads.
    panicked: DebugCallback<Panicked>,
    /// Performance instrumentation recorder bound at construction.
    instruments: K,
    /// Type anchor tying `I`, `S`, and `O`.
    marker: PhantomData<fn(&I, S) -> O>,
}

impl<I, S, O, Open, Step, Finish, Panicked, K>
    SchedulerScopedThreadsAdapter<I, S, O, Open, Step, Finish, Panicked, K>
{
    /// Construct a scoped-thread LPT scheduler adapter with `settings`, callbacks, and `instruments`.
    pub(super) const fn new(
        settings: SchedulerScopedThreadsSettings,
        open: Open,
        step: Step,
        finish: Finish,
        panicked: Panicked,
        instruments: K,
    ) -> Self {
        Self {
            settings,
            budget: InFlightBudgetGate {
                state: Mutex::new(BudgetCounters {
                    in_flight: InFlightByteTotal(0_u64),
                    waiters: WaiterCount(0_usize),
                    oversized_waiters: WaiterCount(0_usize),
                }),
                released: Condvar::new(),
            },
            open: DebugCallback(open),
            step: DebugCallback(step),
            finish: DebugCallback(finish),
            panicked: DebugCallback(panicked),
            instruments,
            marker: PhantomData,
        }
    }

    /// Resolve effective worker count bounded to `[1, entry_count]` for non-empty batches.
    fn resolve_worker_count(&self, entry_count: BatchEntryCount) -> ActiveWorkerCount {
        let count = match self.settings.workers {
            WorkerPolicy::Single => 1_usize,
            WorkerPolicy::Parallel(workers) => workers.0.get().min(entry_count.0).max(1_usize),
        };
        ActiveWorkerCount(count)
    }
}

impl<I, S, O, Open, Step, Finish, Panicked, K> SchedulerOutboundPort<I>
    for SchedulerScopedThreadsAdapter<I, S, O, Open, Step, Finish, Panicked, K>
where
    I: Sync,
    O: WorkerOutput,
    Open: Fn(&I) -> OpenWorkerState<S> + Send + Sync,
    Step: Fn(&I, &mut S, ItemIndex) -> StepVerdict + Send + Sync,
    Finish: Fn(S) -> O + Send + Sync,
    Panicked: Fn() -> O + Send + Sync,
    K: Instruments + Send + Sync,
{
    type Output = O;

    fn run_batch(&self, plan: SchedulePlan, input: &I) -> WorkerOutputs<Self::Output> {
        let start = self
            .instruments
            .enter(PointName::from(SchedulerPoint::RunBatch));
        let worker_count = self.resolve_worker_count(BatchEntryCount(plan.entries.len()));
        let order = ScheduleOrder::from_plan(plan, worker_count);
        let run = ActiveBatchRun::new(
            &order.slots,
            &self.budget,
            self.settings.budget_limit,
            &self.open.0,
            &self.step.0,
            &self.finish.0,
            &self.panicked.0,
        );
        let outputs = if worker_count.0 == 1_usize {
            vec![run.run_worker(input)]
        } else {
            let run_ref = &run;
            let panicked_fn = &self.panicked.0;
            thread::scope(|scope| {
                let mut handles = Vec::with_capacity(worker_count.0);
                for _ in 0_usize..worker_count.0 {
                    handles.push(
                        Builder::new()
                            .stack_size(WORKER_STACK_BYTES)
                            .spawn_scoped(scope, move || run_ref.run_worker(input)),
                    );
                }
                handles
                    .into_iter()
                    .map(|spawned| match spawned {
                        Ok(handle) => match handle.join() {
                            Ok(output) => output,
                            Err(_) => panicked_fn(),
                        },
                        Err(_) => panicked_fn(),
                    })
                    .collect()
            })
        };
        self.instruments.leave(start, &[]);
        WorkerOutputs(outputs)
    }
}
