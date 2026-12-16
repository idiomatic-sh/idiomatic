//! Exercise the same file contract on the outer worker and nested producer.
use super::interface::FileRunServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorName;
use crate::prefix::types::PrefixResolution;
use crate::prepare::types::PreparedProgram;
use crate::run::types::NodeTable;
use crate::steps::types::PlanNodeId;
use crate::stops::types::StopAnswer;
use crate::test_operations;
use crate::test_tables::TestTable;
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use instrumentation::Off;
use ryo_tree::tree_read::types::Presence;

/// Both failures must leave the same session available for physical evaluation.
pub(crate) fn check(
    service: &mut impl FileRunServicePort<Table = TestTable>,
    plan: &PreparedProgram,
    node: PlanNodeId,
) {
    assert_eq!(
        service.as_of_excluding(plan, node, &[]),
        Err(OperatorFault::WrongOperation)
    );
    assert_eq!(
        service.run(plan, u32::MAX.into()),
        Err(OperatorFault::NotRun)
    );
    assert_eq!(service.stopped(plan, node), StopAnswer::Proceed);
    assert_eq!(service.is_known_empty(plan, node), Presence::Absent);
    assert!(matches!(
        service.try_materialize(plan, node),
        Ok(PrefixResolution::Fallback)
    ));
    assert_eq!(service.run(plan, node), Ok(()));
    assert_eq!(service.run(plan, node), Ok(()));
}

#[test]
fn repeated_demands_after_failure_share_one_materialization() -> Result<(), OperatorFault> {
    let mut work = test_operations::workload(OperatorName::Project, 3, Off)?;
    check(
        &mut super::factory::new(&mut work.worker, &mut work.input, &mut work.context),
        &work.plan,
        work.node,
    );
    assert_eq!(u64::from(work.worker.counts().step_runs), 1);
    let NodeTable::Materialized(output) = work.worker.table(work.node) else {
        panic!("expected projected rows")
    };
    assert_eq!(output.rows_as_words(), [[0, 0], [0, 1], [1, 2]]);
    Ok(())
}
