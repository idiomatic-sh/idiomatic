//! Verify axis traversal helpers execute over native and materialized hierarchies.
use super::service::{axis_extent, tree_links};
use crate::test_operations::workload;
use crate::test_worker::execute;
use crate::{NativeExtent, NodeTable, OperatorName};
use instrumentation::Off;

#[test]
fn resolves_axis_extent_and_executes_axis_workload() {
    let mut work = workload(OperatorName::Axis, 4, Off).expect("axis workload builds");
    let bound = crate::prepare::service::bound_node(&work.plan, work.node);
    let extent = axis_extent(&work.plan, bound, &work.input).expect("axis extent resolves");
    let _links = tree_links::<crate::test_tables::Store, _, crate::test_tables::TestReader<'_>>(
        &work.input,
        NativeExtent::Own,
    );
    assert!(matches!(
        extent,
        NativeExtent::Filled | NativeExtent::Own | NativeExtent::Whole
    ));
    let output = execute(&mut work).expect("axis executes");
    assert!(matches!(
        output,
        NodeTable::Materialized(_) | NodeTable::Empty
    ));
}
