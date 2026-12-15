//! Ordered joins reject malformed shapes and can continue on their shared output layout.
use crate::kernels::concepts::execution_binding::interface::ExecutionBindingServicePort as _;
use crate::kernels::concepts::ordered_sets::interface::OrderedSetsServicePort;
use crate::prepare::service as prepare;
use crate::prepare::types::BoundNode;
use crate::test_tables::{Store, TestTable};
use crate::{OperatorCall, OperatorFault, OperatorName, test_operations, test_worker};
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
    check(
        &mut super::super::super::factory::new(&mut worker.execution(&mut frame)),
        node,
        &tables,
    );
}

fn check<'scope, 'frame>(
    service: &mut impl OrderedSetsServicePort<'scope, 'frame, Store>,
    node: &BoundNode,
    tables: &[TestTable],
) {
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
        service.as_of(foreign, near, &left, &right),
        Err(OperatorFault::ShapeMismatch)
    );
    assert_eq!(service.as_of(node, near, &left, &right), Ok(()));
    assert_eq!(
        service.run_paired(foreign, &left, &right),
        Err(OperatorFault::WrongOperation)
    );
    assert_eq!(service.run_paired(node, &left, &right), Ok(()));
    assert_eq!(
        service.ordered_match(foreign, ordered, &left, &right),
        Err(OperatorFault::ShapeMismatch)
    );
    assert_eq!(service.ordered_match(pair, ordered, &left, &right), Ok(()));
}
