//! Set operations reject malformed joins and recipes before writing to their common row layout.
use crate::kernels::concepts::execution_binding::interface::ExecutionBindingServicePort as _;
use crate::kernels::concepts::ordered_sets::interface::OrderedSetsServicePort;
use crate::operator_catalog::collections::operators::union::types::UnionSource;
use crate::prepare::service as prepare;
use crate::prepare::types::BoundNode;
use crate::test_tables::{Store, TestTable};
use crate::{OperatorCall, OperatorFault, OperatorName, test_operations, test_worker};
use instrumentation::Off;
use ryo_table::table::types::RowHit;
use std::cell::OnceCell;

#[test]
fn valid_inputs_can_follow_refused_inputs() {
    let mut work = test_operations::workload(OperatorName::Union, 4, Off).unwrap();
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

    let intersection = test_operations::workload(OperatorName::Intersection, 4, Off).unwrap();
    let member = prepare::bound_node(&intersection.plan, intersection.node);
    let antijoin = test_operations::workload(OperatorName::Antijoin, 4, Off).unwrap();
    let anti = prepare::bound_node(&antijoin.plan, antijoin.node);
    assert_eq!(node.shape, member.shape);
    assert_eq!(node.shape, anti.shape);
    let OperatorCall::Antijoin(args) = &anti.call else {
        panic!("missing anti arguments")
    };
    let union = node.binding.as_deref().unwrap().as_ref();
    let membership = member.binding.as_deref().unwrap().as_ref();
    let invalid = foreign.binding.as_deref().unwrap().as_ref();
    let sources = [0_usize, 1].map(|index| UnionSource {
        input: index.into(),
        reader: tables[index].reader(),
    });
    assert_eq!(
        service.union_many(node, invalid, &sources),
        Err(OperatorFault::Unbound)
    );
    assert_eq!(service.union_many(node, union, &sources), Ok(()));
    assert_eq!(
        service.membership(invalid, &left, &right, RowHit::Hit),
        Err(OperatorFault::Unbound)
    );
    assert_eq!(
        service.membership(membership, &left, &right, RowHit::Hit),
        Ok(())
    );
    assert_eq!(
        service.finish_antijoin(foreign, args, &left, &right, None),
        Err(OperatorFault::MissingInput)
    );
    assert_eq!(
        service.finish_antijoin(anti, args, &left, &right, None),
        Ok(())
    );
    assert_eq!(
        service.finish_anti_owned(foreign, args, &left, tables[1].clone()),
        Err(OperatorFault::MissingInput)
    );
    assert_eq!(
        service.finish_anti_owned(anti, args, &left, tables[1].clone()),
        Ok(())
    );
}
