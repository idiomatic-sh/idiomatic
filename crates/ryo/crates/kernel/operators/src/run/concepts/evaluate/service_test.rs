//! Verify demanded node evaluation publishes rows and counts steps.
use super::service::evaluate_node;
use crate::run::service::counts;
use crate::test_operations::workload;
use crate::{NodeTable, OperatorName};
use instrumentation::Off;

#[test]
fn evaluates_demanded_node_and_records_step_counts() {
    let mut work = workload(OperatorName::Project, 3, Off).expect("project workload");
    let stops = crate::StopsService::new(Off);
    let kernels = crate::test_worker::kernels(Off);
    evaluate_node(
        &work.driver,
        &kernels,
        &stops,
        &Off,
        &work.plan,
        work.node,
        &mut work.worker,
        &mut work.input,
        &mut work.context,
        None,
    )
    .expect("evaluation succeeds");
    let output = crate::run::service::table(&work.worker, work.node);
    assert!(matches!(output, NodeTable::Materialized(_)));
    assert_eq!(u64::from(counts(&work.worker).step_runs), 1);
}
