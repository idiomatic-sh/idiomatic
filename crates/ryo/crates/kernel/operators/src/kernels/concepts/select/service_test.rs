//! Verify select kernel execution and seeded target recognition on worker buffers.
use super::service::seeded_target;
use crate::test_operations::workload;
use crate::test_worker::execute;
use crate::{NodeTable, OperatorName};
use instrumentation::Off;

#[test]
fn runs_select_kernel_end_to_end() {
    let mut work = workload(OperatorName::Select, 4, Off).expect("select workload builds");
    let bound = crate::prepare::service::bound_node(&work.plan, work.node);
    if let (crate::OperatorCall::Select(args), Some(step)) = (&bound.call, &bound.binding)
        && let crate::kernels::concepts::recipe::types::BoundOperation::Select(selection) =
            &step.as_ref().as_ref().data
    {
        assert!(seeded_target(&work.plan, &work.worker, bound, selection, args).is_none());
    }
    let output = execute(&mut work).expect("select executes");
    assert!(matches!(output, NodeTable::Materialized(_)));
}
