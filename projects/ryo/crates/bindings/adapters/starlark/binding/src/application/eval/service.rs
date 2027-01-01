//! Measured application service coordinating LPT scheduling, DSL discovery, and outbound VM batch evaluation.

use super::interface::EvalServicePort;
use crate::domain::dsl::interface::DslServicePort;
use crate::domain::schedule::interface::ScheduleServicePort;
use crate::domain::schedule::types::{
    EntryWeight, IndexedQueryOutcomes, IndexedQueryResult, RuleSlot,
};
use crate::outbound::vm::interface::VmOutboundPort;
use crate::outbound::vm::types::{VmBatchRequest, VmSlot, VmWorkerCount};
use instrumentation::{Instruments, PointName};
use ryo::query::Rule;
use ryo_bindings::binding::errors::BindingError;
use ryo_bindings::binding::types::{LoadedRules, Request};

/// Static collaborator environment for [`EvalService`].
pub(crate) trait EvalEnv: Send + Sync {
    /// Pure LPT batch scheduler.
    type Schedule: ScheduleServicePort;
    /// Pure query-DSL evaluation service.
    type Dsl: DslServicePort;
    /// Outbound script evaluation VM.
    type Vm: VmOutboundPort;
    /// Instrumentation recorder.
    type Instruments: Instruments;
}

/// Measured application service orchestrating scheduled Starlark rule evaluation.
#[derive(Debug)]
pub(super) struct EvalService<E: EvalEnv> {
    /// LPT batch scheduler.
    schedule: E::Schedule,
    /// Query-DSL service.
    dsl: E::Dsl,
    /// Outbound Starlark VM port.
    vm: E::Vm,
    /// Measurement kit bound at construction.
    instruments: E::Instruments,
}

impl<E: EvalEnv> EvalService<E> {
    /// Bind injected collaborators once at construction.
    pub(super) const fn new(
        schedule: E::Schedule,
        dsl: E::Dsl,
        vm: E::Vm,
        instruments: E::Instruments,
    ) -> Self {
        Self {
            schedule,
            dsl,
            vm,
            instruments,
        }
    }
}

impl<E: EvalEnv> EvalServicePort for EvalService<E> {
    fn eval(&self, request: Request) -> Result<LoadedRules, BindingError> {
        self.instruments.measure(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(EvalService.eval)
            )),
            || {
                drop(self.dsl.globals());
                let weights: Vec<EntryWeight> = request
                    .entries
                    .iter()
                    .map(|entry| EntryWeight(entry.source.0.len()))
                    .collect();
                let planned = self.schedule.plan_batch(&weights);
                let vm_order: Vec<VmSlot> = planned
                    .work_order
                    .iter()
                    .map(|slot| VmSlot(slot.0))
                    .collect();
                let raw_outcomes = self.vm.evaluate_batch(VmBatchRequest {
                    request: &request,
                    work_order: &vm_order,
                    worker_count: VmWorkerCount(planned.worker_count.0),
                })?;
                let indexed: Vec<IndexedQueryResult> = raw_outcomes
                    .0
                    .into_iter()
                    .map(|item| IndexedQueryResult {
                        slot: RuleSlot(item.slot.0),
                        outcome: item.outcome,
                    })
                    .collect();
                let queries = self
                    .schedule
                    .collect_queries(IndexedQueryOutcomes(indexed))?;
                Ok(LoadedRules(
                    request
                        .entries
                        .into_iter()
                        .zip(queries.0)
                        .map(|(entry, query)| Rule {
                            id: entry.id,
                            query,
                        })
                        .collect(),
                ))
            },
        )
    }
}
