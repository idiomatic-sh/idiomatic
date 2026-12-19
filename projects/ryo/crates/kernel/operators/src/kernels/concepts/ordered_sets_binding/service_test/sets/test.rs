//! Set operations reject malformed joins and recipes before writing to their common row layout.
use crate::kernels::concepts::kernel_execution::interface::KernelExecutionServicePort;
use crate::kernels::concepts::ordered_sets::types::RightAccess;
use crate::kernels::concepts::ordered_sets_binding::interface::{
    OrderedAntiOwnedServicePort as _, OrderedPairSetsServicePort as _,
    OrderedSetsBindingServicePort,
};
use crate::operator_catalog::collections::operators::union::types::UnionSource;
use crate::prepare::types::BoundNode;
use crate::test_tables::{Store, TestTable};
use crate::{
    operator_catalog::errors::OperatorFault, operator_catalog::types::OperatorCall,
    operator_catalog::types::OperatorName, test_operations,
};
use instrumentation::Off;
use ryo_table::table::types::RowHit;
use std::cell::OnceCell;
use std::ops::Index;

#[test]
fn valid_inputs_can_follow_refused_inputs() {
    let mut work = test_operations::workload(OperatorName::Union, 4, Off).unwrap();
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

    let intersection = test_operations::workload(OperatorName::Intersection, 4, Off).unwrap();
    let member = Index::index(intersection.plan.as_ref(), intersection.node);
    let antijoin = test_operations::workload(OperatorName::Antijoin, 4, Off).unwrap();
    let anti = Index::index(antijoin.plan.as_ref(), antijoin.node);
    assert_eq!(node.shape, member.shape);
    assert_eq!(node.shape, anti.shape);
    let OperatorCall::Antijoin(args) = &anti.call else {
        panic!("missing anti arguments")
    };
    let union = node.binding.as_deref().unwrap();
    let membership = member.binding.as_deref().unwrap();
    let invalid = foreign.binding.as_deref().unwrap();
    let sources = [0_usize, 1].map(|index| UnionSource {
        input: index.into(),
        reader: tables[index].reader(),
    });
    assert_eq!(
        super::super::union(execution, node, invalid, &sources),
        Err(OperatorFault::Unbound)
    );
    super::super::verify_output(execution.frame(), mark, &Err(OperatorFault::Unbound));
    assert_eq!(
        super::super::union(execution, node, union, &sources),
        Ok(())
    );
    super::super::verify_output(execution.frame(), mark, &Ok(()));
    assert_eq!(
        <E::Worker as OrderedSetsBindingServicePort>::PairSession::from((
            execution.worker().set_policy(),
            (execution.frame(), &left, &right),
        ))
        .membership(invalid, RowHit::Hit),
        Err(OperatorFault::Unbound)
    );
    super::super::verify_output(execution.frame(), mark, &Err(OperatorFault::Unbound));
    assert_eq!(
        <E::Worker as OrderedSetsBindingServicePort>::PairSession::from((
            execution.worker().set_policy(),
            (execution.frame(), &left, &right),
        ))
        .membership(membership, RowHit::Hit),
        Ok(())
    );
    super::super::verify_output(execution.frame(), mark, &Ok(()));
    assert_eq!(
        <E::Worker as OrderedSetsBindingServicePort>::PairSession::from((
            execution.worker().set_policy(),
            (execution.frame(), &left, &right),
        ))
        .finish_antijoin(foreign, args, RightAccess::ReaderOnly),
        Err(OperatorFault::MissingInput)
    );
    super::super::verify_output(execution.frame(), mark, &Err(OperatorFault::MissingInput));
    assert_eq!(
        <E::Worker as OrderedSetsBindingServicePort>::PairSession::from((
            execution.worker().set_policy(),
            (execution.frame(), &left, &right),
        ))
        .finish_antijoin(anti, args, RightAccess::ReaderOnly),
        Ok(())
    );
    super::super::verify_output(execution.frame(), mark, &Ok(()));
    assert_eq!(
        <E::Worker as OrderedSetsBindingServicePort>::AntiOwnedSession::from((
            execution.worker().set_policy(),
            (execution.frame(), &left),
        ))
        .finish_anti_owned(foreign, args, tables[1].clone()),
        Err(OperatorFault::MissingInput)
    );
    super::super::verify_output(execution.frame(), mark, &Err(OperatorFault::MissingInput));
    assert_eq!(
        <E::Worker as OrderedSetsBindingServicePort>::AntiOwnedSession::from((
            execution.worker().set_policy(),
            (execution.frame(), &left),
        ))
        .finish_anti_owned(anti, args, tables[1].clone()),
        Ok(())
    );
    super::super::verify_output(execution.frame(), mark, &Ok(()));
}
