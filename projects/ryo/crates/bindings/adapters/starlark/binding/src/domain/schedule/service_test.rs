//! Unit proofs for `ScheduleService` covering LPT ordering, worker caps, and deterministic flattening.

use super::constants::MAX_PARALLEL_WORKERS;
use super::factory;
use super::interface::ScheduleServicePort;
use super::types::{
    EntryWeight, IndexedQueryOutcomes, IndexedQueryResult, OrderedQueries, RuleSlot, WorkerTotal,
};
use instrumentation::Off;
use ryo::query::select::{Query, Selector};
use ryo_bindings::binding::errors::BindingError;
use ryo_bindings::binding::types::ErrorDetail;

/// Shared behavioral contract exercised against every `ScheduleServicePort` implementation.
fn check(service: &impl ScheduleServicePort) {
    let weights = [
        EntryWeight(10_usize),
        EntryWeight(80_usize),
        EntryWeight(40_usize),
        EntryWeight(80_usize),
        EntryWeight(5_usize),
    ];
    let plan = service.plan_batch(&weights);
    assert_eq!(
        plan.work_order,
        vec![
            RuleSlot(1_usize),
            RuleSlot(3_usize),
            RuleSlot(2_usize),
            RuleSlot(0_usize),
            RuleSlot(4_usize),
        ]
    );
    assert_eq!(plan.worker_count, WorkerTotal(MAX_PARALLEL_WORKERS));

    let collected = service
        .collect_queries(IndexedQueryOutcomes(vec![
            IndexedQueryResult {
                slot: RuleSlot(1_usize),
                outcome: Ok(Query::of(Selector::ast("call"))),
            },
            IndexedQueryResult {
                slot: RuleSlot(0_usize),
                outcome: Ok(Query::of(Selector::ast("ident"))),
            },
        ]))
        .expect("all ok outcomes collect in slot order");
    assert_eq!(
        collected,
        OrderedQueries(vec![
            Query::of(Selector::ast("ident")),
            Query::of(Selector::ast("call")),
        ])
    );

    let err = service.collect_queries(IndexedQueryOutcomes(vec![
        IndexedQueryResult {
            slot: RuleSlot(1_usize),
            outcome: Err(BindingError::Evaluation(ErrorDetail(Box::from("later")))),
        },
        IndexedQueryResult {
            slot: RuleSlot(0_usize),
            outcome: Err(BindingError::Evaluation(ErrorDetail(Box::from("earlier")))),
        },
    ]));
    assert_eq!(
        err,
        Err(BindingError::Evaluation(ErrorDetail(Box::from("earlier"))))
    );
}

#[test]
fn schedule_service_orders_lpt_and_preserves_lowest_failing_slot() {
    let service = factory::new(Off);
    check(&service);
}
