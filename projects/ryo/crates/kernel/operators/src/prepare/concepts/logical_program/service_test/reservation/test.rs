use super::super::super::interface::LogicalProgramServicePort;
use crate::prepare::types::{LogicalCapacity, LogicalProgram};
use instrumentation::Off;
use ryo_table::table::types::Count;

#[test]
fn reservation_preallocates_each_column_without_registering_rows() {
    check(&super::super::super::factory::new(Off));
}

fn check(service: &impl LogicalProgramServicePort) {
    let mut graph = LogicalProgram::default();
    let expected = LogicalProgram::default();
    let capacity = LogicalCapacity {
        sources: Count::from(2_usize),
        nodes: Count::from(4_usize),
        emits: Count::from(3_usize),
    };
    assert_eq!(graph.as_ref().nodes.capacity(), 0);
    let requested = 4_usize;
    assert_ne!(graph.as_ref().nodes.capacity(), requested);
    service.reserve_logical(&mut graph, capacity);
    assert_eq!(graph.as_ref().nodes.capacity(), requested);
    assert!(graph.as_ref().subjects.capacity() >= 4);
    assert!(graph.as_ref().emits.capacity() >= 3);
    assert!(graph.as_ref().sources.capacity() >= 2);
    assert_eq!(graph, expected);
}
