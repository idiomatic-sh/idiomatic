//! Verify frame input resolution supplies relation and producer rows.
use super::service::lent_relation;
use crate::run::interface::Run as _;
use crate::run::types::RunPhase;
use crate::test_operations::workload;
use crate::{NodeTable, OperatorName};
use instrumentation::Off;

#[test]
fn reads_lent_relation_inputs_for_union() {
    let mut work = workload(OperatorName::Union, 3, Off).expect("union workload");
    assert!(
        lent_relation(
            &work.plan,
            work.node,
            &work.worker,
            &RunPhase::File(0.into())
        )
        .is_none()
    );
    let kernels = crate::test_worker::kernels(Off);
    let driver = crate::RunService::new(kernels, crate::StopsService::new(Off), Off);
    driver
        .run(
            &work.plan,
            work.node,
            &mut work.worker,
            &mut work.input,
            &mut work.context,
        )
        .expect("union executes");
    let output = crate::run::service::table(&work.worker, work.node);
    assert!(matches!(output, NodeTable::Materialized(_)));
}
