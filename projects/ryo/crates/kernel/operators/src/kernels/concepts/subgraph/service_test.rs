//! Verify closed partition-keyed subgraph detection and frame-slot vacancy checks.
use super::schema::SlotAvailability;
use super::service::{partition_subgraph_entry, subgraph_slots_availability};
use crate::run::types::RunPhase;
use crate::test_operations::workload;
use crate::test_worker::execute;
use crate::{NodeTable, OperatorName};
use instrumentation::Off;

#[test]
fn slot_availability_and_partition_entry_respect_memo_state() {
    let mut work = workload(OperatorName::Select, 3, Off).expect("select workload");
    assert_eq!(
        subgraph_slots_availability(&work.worker, &[work.node]),
        SlotAvailability::Vacant
    );
    let _entry = partition_subgraph_entry(
        &work.plan,
        &work.worker,
        &RunPhase::File(0.into()),
        work.node,
        0.into(),
    )
    .expect("partition_subgraph_entry succeeds on valid node");
    let output = execute(&mut work).expect("select executes");
    assert!(matches!(
        output,
        NodeTable::Materialized(_) | NodeTable::Empty
    ));
    assert_eq!(
        subgraph_slots_availability(&work.worker, &[work.node]),
        SlotAvailability::Occupied
    );
}
