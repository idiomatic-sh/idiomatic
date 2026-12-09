//! Verify frame input resolution supplies relation and producer rows.
use super::service::worker_step;
use crate::test_operations::workload;
use crate::test_worker::execute;
use crate::{NodeTable, OperatorName};
use instrumentation::Off;

#[test]
fn reads_lent_relation_inputs_for_union() {
    let mut work = workload(OperatorName::Union, 3, Off).expect("union workload");
    let kernels = crate::test_worker::kernels(Off);
    let driver = crate::RunService::new(kernels, crate::StopsService::new(Off), Off);
    let step = worker_step(
        &driver,
        &work.plan,
        work.node,
        &mut work.worker,
        &work.input,
        &mut work.context,
    )
    .expect("worker step prepares");
    assert_eq!(step.as_ref().as_ref().name, OperatorName::Union);
    let output = execute(&mut work).expect("union executes");
    assert!(matches!(output, NodeTable::Materialized(_)));
}
