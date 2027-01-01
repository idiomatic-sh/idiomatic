//! Measured LPT work-order planner and deterministic outcome flattener.

use super::constants::MAX_PARALLEL_WORKERS;
use super::interface::ScheduleServicePort;
use super::types::{
    EntryWeight, IndexedQueryOutcomes, OrderedQueries, PlannedBatch, RuleSlot, WorkerTotal,
};
use instrumentation::{Instruments, PointName};
use ryo_bindings::binding::errors::BindingError;

/// Weighted rule slot paired once before LPT sorting.
#[derive(Clone, Copy)]
struct WeightedSlot {
    /// `ScriptEntry` byte weight.
    weight: EntryWeight,
    /// Original zero-based entry index.
    slot: RuleSlot,
}

/// Measured pure service computing LPT work orders and deterministic query sequences.
#[derive(Clone, Debug)]
pub(super) struct ScheduleService<I: Instruments> {
    /// Measurement kit bound at construction.
    instruments: I,
}

impl<I: Instruments> ScheduleService<I> {
    /// Bind the measurement kit once at construction.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

/// Sort indices descending by weight with ascending index tie-break.
fn compute_lpt_plan(weights: &[EntryWeight]) -> PlannedBatch {
    let mut ranked: Vec<WeightedSlot> = weights
        .iter()
        .copied()
        .enumerate()
        .map(|(idx, weight)| WeightedSlot {
            weight,
            slot: RuleSlot(idx),
        })
        .collect();
    ranked.sort_unstable_by(|lhs, rhs| {
        rhs.weight
            .cmp(&lhs.weight)
            .then_with(|| lhs.slot.cmp(&rhs.slot))
    });
    let work_order: Vec<RuleSlot> = ranked.into_iter().map(|item| item.slot).collect();
    let worker_count = WorkerTotal(weights.len().min(MAX_PARALLEL_WORKERS));
    PlannedBatch {
        work_order,
        worker_count,
    }
}

impl<I: Instruments> ScheduleServicePort for ScheduleService<I> {
    fn plan_batch(&self, weights: &[EntryWeight]) -> PlannedBatch {
        self.instruments.measure_leaf(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ScheduleService.plan_batch)
            )),
            || compute_lpt_plan(weights),
        )
    }

    fn collect_queries(
        &self,
        mut outcomes: IndexedQueryOutcomes,
    ) -> Result<OrderedQueries, BindingError> {
        self.instruments.measure_leaf(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ScheduleService.collect_queries)
            )),
            || {
                outcomes.0.sort_unstable_by_key(|item| item.slot);
                outcomes
                    .0
                    .into_iter()
                    .map(|item| item.outcome)
                    .collect::<Result<Vec<_>, BindingError>>()
                    .map(OrderedQueries)
            },
        )
    }
}
