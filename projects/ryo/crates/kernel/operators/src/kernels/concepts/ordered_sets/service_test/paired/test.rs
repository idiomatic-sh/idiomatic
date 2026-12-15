//! Ordered joins reject malformed shapes and can continue on their shared output layout.
use crate::kernels::concepts::execution_binding::interface::ExecutionBindingServicePort as _;
use crate::kernels::concepts::kernel_execution::interface::KernelExecutionServicePort;
use crate::kernels::concepts::ordered_sets::interface::OrderedSetsServicePort as _;
use crate::kernels::concepts::ordered_sets_binding::interface::OrderedSetsBindingServicePort as _;
use crate::prepare::service as prepare;
use crate::prepare::types::BoundNode;
use crate::test_tables::{Store, TestTable};
use crate::{
    operator_catalog::errors::OperatorFault, operator_catalog::types::OperatorCall,
    operator_catalog::types::OperatorName, test_operations, test_worker,
};
use instrumentation::Off;
use std::cell::OnceCell;

#[test]
fn valid_inputs_can_follow_refused_inputs() {
    let mut work = test_operations::workload(OperatorName::AsOf, 4, Off).unwrap();
    let worker = test_worker::kernels(ryo_symbols::factory::new(Off), Off);
    let tables = work.input.tables.clone();
    let slots = [const { OnceCell::new() }; 2];
    let mut frame = super::super::prepared_frame(&mut work, &slots);
    let node = prepare::bound_node(frame.program, frame.node);
    check(&mut worker.execution(&mut frame), node, &tables);
}

fn check<'scope, 'frame>(
    execution: &mut impl KernelExecutionServicePort<'scope, 'frame, Store = Store>,
    node: &BoundNode,
    tables: &[TestTable],
) {
    let mark = execution.frame().buffers.scratch.temporaries.len();
    let unrelated = test_operations::workload(OperatorName::Rows, 4, Off).unwrap();
    let foreign = prepare::bound_node(&unrelated.plan, unrelated.node);
    assert_eq!(tables.len(), 2);
    let left = tables[0].reader();
    let right = tables[1].reader();

    let matched = test_operations::workload(OperatorName::OrderedMatch, 4, Off).unwrap();
    let pair = prepare::bound_node(&matched.plan, matched.node);
    assert_eq!(node.shape, pair.shape);
    let OperatorCall::AsOf(near) = &node.call else {
        panic!("missing nearest-pair arguments")
    };
    let OperatorCall::OrderedMatch(ordered) = &pair.call else {
        panic!("missing ordered arguments")
    };
    assert_eq!(
        execution.ordered_sets().as_of(foreign, near, &left, &right),
        Err(OperatorFault::ShapeMismatch)
    );
    super::super::verify_output(execution.frame(), mark, &Err(OperatorFault::ShapeMismatch));
    assert_eq!(
        execution.ordered_sets().as_of(node, near, &left, &right),
        Ok(())
    );
    super::super::verify_output(execution.frame(), mark, &Ok(()));
    assert_eq!(
        execution.ordered_sets().run_paired(foreign, &left, &right),
        Err(OperatorFault::WrongOperation)
    );
    super::super::verify_output(execution.frame(), mark, &Err(OperatorFault::WrongOperation));
    assert_eq!(
        execution.ordered_sets().run_paired(node, &left, &right),
        Ok(())
    );
    super::super::verify_output(execution.frame(), mark, &Ok(()));
    assert_eq!(
        execution
            .ordered_sets()
            .ordered_match(foreign, ordered, &left, &right),
        Err(OperatorFault::ShapeMismatch)
    );
    super::super::verify_output(execution.frame(), mark, &Err(OperatorFault::ShapeMismatch));
    assert_eq!(
        execution
            .ordered_sets()
            .ordered_match(pair, ordered, &left, &right),
        Ok(())
    );
    super::super::verify_output(execution.frame(), mark, &Ok(()));
}
