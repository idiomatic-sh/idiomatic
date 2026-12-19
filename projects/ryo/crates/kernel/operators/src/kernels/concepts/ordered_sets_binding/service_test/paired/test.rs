//! Ordered joins reject malformed shapes and can continue on their shared output layout.
use crate::kernels::concepts::kernel_execution::interface::KernelExecutionServicePort;
use crate::kernels::concepts::ordered_sets_binding::interface::{
    OrderedAlignedSetsServicePort as _, OrderedSetsBindingServicePort,
};
use crate::prepare::types::BoundNode;
use crate::test_tables::{Store, TestTable};
use crate::{
    operator_catalog::errors::OperatorFault, operator_catalog::types::OperatorCall,
    operator_catalog::types::OperatorName, test_operations,
};
use instrumentation::Off;
use std::cell::OnceCell;
use std::ops::Index;

#[test]
fn valid_inputs_can_follow_refused_inputs() {
    let mut work = test_operations::workload(OperatorName::AsOf, 4, Off).unwrap();
    let worker = crate::test_kernels::worker(crate::kernel_fixture::symbols(Off), Off);
    let tables = work.input.tables.clone();
    let slots = [const { OnceCell::new() }; 2];
    let mut frame = super::super::prepared_frame(&mut work, &slots);
    let node = Index::index(frame.program.as_ref(), frame.node);
    check(
        &mut crate::kernels::concepts::kernel_execution::interface_test::open(&worker, &mut frame),
        node,
        &tables,
    );
}

fn check<'scope, 'frame, E>(execution: &mut E, node: &BoundNode, tables: &[TestTable])
where
    E: KernelExecutionServicePort<'scope, 'frame, Store = Store>,
{
    let mark = execution.frame().buffers.scratch.temporaries.len();
    let unrelated = test_operations::workload(OperatorName::Rows, 4, Off).unwrap();
    let foreign = Index::index(unrelated.plan.as_ref(), unrelated.node);
    assert_eq!(tables.len(), 2);
    let left = tables[0].reader();
    let right = tables[1].reader();

    let matched = test_operations::workload(OperatorName::OrderedMatch, 4, Off).unwrap();
    let pair = Index::index(matched.plan.as_ref(), matched.node);
    assert_eq!(node.shape, pair.shape);
    let OperatorCall::AsOf(near) = &node.call else {
        panic!("missing nearest-pair arguments")
    };
    let OperatorCall::OrderedMatch(ordered) = &pair.call else {
        panic!("missing ordered arguments")
    };
    assert_eq!(
        <E::Worker as OrderedSetsBindingServicePort>::AlignedSession::from((
            execution.worker().set_policy(),
            (execution.frame(), &left, &right),
        ))
        .as_of(foreign, near),
        Err(OperatorFault::ShapeMismatch)
    );
    super::super::verify_output(execution.frame(), mark, &Err(OperatorFault::ShapeMismatch));
    assert_eq!(
        <E::Worker as OrderedSetsBindingServicePort>::AlignedSession::from((
            execution.worker().set_policy(),
            (execution.frame(), &left, &right),
        ))
        .as_of(node, near),
        Ok(())
    );
    super::super::verify_output(execution.frame(), mark, &Ok(()));
    assert_eq!(
        <E::Worker as OrderedSetsBindingServicePort>::AlignedSession::from((
            execution.worker().set_policy(),
            (execution.frame(), &left, &right),
        ))
        .run_paired(foreign),
        Err(OperatorFault::WrongOperation)
    );
    super::super::verify_output(execution.frame(), mark, &Err(OperatorFault::WrongOperation));
    assert_eq!(
        <E::Worker as OrderedSetsBindingServicePort>::AlignedSession::from((
            execution.worker().set_policy(),
            (execution.frame(), &left, &right),
        ))
        .run_paired(node),
        Ok(())
    );
    super::super::verify_output(execution.frame(), mark, &Ok(()));
    assert_eq!(
        <E::Worker as OrderedSetsBindingServicePort>::AlignedSession::from((
            execution.worker().set_policy(),
            (execution.frame(), &left, &right),
        ))
        .ordered_match(foreign, ordered),
        Err(OperatorFault::ShapeMismatch)
    );
    super::super::verify_output(execution.frame(), mark, &Err(OperatorFault::ShapeMismatch));
    assert_eq!(
        <E::Worker as OrderedSetsBindingServicePort>::AlignedSession::from((
            execution.worker().set_policy(),
            (execution.frame(), &left, &right),
        ))
        .ordered_match(pair, ordered),
        Ok(())
    );
    super::super::verify_output(execution.frame(), mark, &Ok(()));
}
