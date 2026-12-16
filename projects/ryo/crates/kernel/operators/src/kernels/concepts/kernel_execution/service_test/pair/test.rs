//! Pair dispatch joins only the shared key and publishes it once.
use crate::compare::types::{
    Comparator, ExpressionColumn, PlanExpression, RowComparison, SourceAlias,
};
use crate::kernels::concepts::execute::schema::KernelProgress;
use crate::kernels::concepts::execute::schema::PairProbeState;
use crate::kernels::concepts::kernel_dispatch::interface::KernelDispatchServicePort;
use crate::kernels::concepts::kernel_execution::interface::KernelExecutionServicePort;
use crate::kernels::concepts::keyed::schema::{PairProbePhase, SelectedKey};
use crate::kernels::concepts::partner_descent::interface::PartnerDescentServicePort;
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::kernels::schema::PairDescent;
use crate::kernels::service_test;
use crate::operands::types::NullKeyPolicy;
use crate::operands::types::{
    CountMark, ProbeMark, RowCondition, SelectItem, SelectSource, SelectedColumns,
};
use crate::operator_catalog::collections::operators::select::types::ProjectedColumn;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::{OperatorCall, SelectArguments};
use crate::prepare::types::PlanInput;
use crate::run::types::{NodeTable, TableHandle};
use crate::test_tables::{Store, TestTable};
use crate::test_worker;
use instrumentation::Off;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use std::cell::OnceCell;

fn item(alias: &str) -> PlanExpression {
    PlanExpression::Column(ExpressionColumn {
        alias: SourceAlias::Written(alias.to_owned().into()),
        column: "item".to_owned().into(),
    })
}

#[test]
fn join_the_shared_item() {
    let (shape, _, _) = service_test::unary();
    let call = OperatorCall::Select(SelectArguments {
        sources: vec![
            SelectSource {
                step: 0.into(),
                alias: SourceAlias::Written("a".to_owned().into()),
            },
            SelectSource {
                step: 1.into(),
                alias: SourceAlias::Written("b".to_owned().into()),
            },
        ],
        columns: SelectedColumns::Items(
            vec![SelectItem {
                name: "shared".to_owned().into(),
                value: item("a"),
            }]
            .into(),
        ),
        condition: RowCondition::Tested(
            PlanExpression::Compare(RowComparison {
                comparator: Comparator::Equal,
                left: Box::new(item("a")),
                right: Box::new(item("b")),
            })
            .into(),
        ),
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    });
    let mut work = test_worker::restore(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &call,
        [PlanInput::Relation(0.into()), PlanInput::Relation(1.into())],
        &[shape.clone(), shape.clone()],
        vec![
            TestTable::from_rows(&shape, &[&[3], &[8]]),
            TestTable::from_rows(&shape, &[&[8], &[9]]),
        ],
        Off,
    )
    .unwrap();
    let partner = work.input.tables[1].clone();
    let slots = [const { OnceCell::new() }; 2];
    let mut frame = super::super::evaluation(&mut work, &slots);
    let owner = service_test::worker(ryo_symbols::factory::new(Off), Off);
    check(
        &mut super::super::super::factory::new(&owner, &mut frame),
        &partner,
    );
}

fn check<'scope, 'r>(
    service: &mut (
             impl KernelExecutionServicePort<'scope, 'r, Store = Store>
             + KernelDispatchServicePort<'r, Store, Off>
             + PartnerDescentServicePort<'r, Store>
         ),
    partner: &TestTable,
) {
    let frame = service.frame();
    let node = &frame.program.as_ref()[frame.node];
    let step = node.binding.as_deref().unwrap();
    let OperatorCall::Select(args) = &node.call else {
        panic!("expected select")
    };
    let BoundOperation::Select(select) = &step.as_ref().data else {
        panic!("expected a bound select")
    };
    let owner = frame.node;
    frame.node = u32::MAX.into();
    assert_eq!(
        service.step_select_pair(node, select, args, &mut super::super::pending()),
        Err(OperatorFault::NotRun)
    );
    super::super::prepare_output(service, owner);
    assert_eq!(
        service.step_select_pair(node, select, args, &mut super::super::pending()),
        Ok(KernelProgress::Done)
    );
    assert_eq!(service.frame().rows_in, 4_u64.into());
    let NodeTable::Materialized(TableHandle::Owned(rows)) = &service.frame().output else {
        panic!("pair must publish rows")
    };
    assert_eq!(rows.rows_as_words(), [vec![8]]);

    // The small source cannot benefit from a keyed restriction.
    let active = service.frame();
    let descent = |target_id| PairDescent {
        target_id,
        target_node: node,
        target_col: 0.into(),
        keys: active.buffers.store.each_key(partner, 0.into()),
        policy: NullKeyPolicy::SkipNull,
    };
    let invalid = descent(u32::MAX.into());
    let valid = descent(owner);
    let key = SelectedKey {
        arguments: args,
        term: ProjectedColumn {
            source: 0.into(),
            column: 0.into(),
        },
    };
    let mut probe = PairProbeState {
        phase: None,
        stack: Vec::new(),
    };
    assert_eq!(
        service.descend_pair_select(&mut probe, invalid, key),
        Err(OperatorFault::NotRun)
    );
    assert!(probe.phase.is_none());
    assert_eq!(service.frame().rows_in, 4_u64.into());
    assert_eq!(
        service.descend_pair_select(&mut probe, valid, key),
        Ok(None)
    );
    assert!(matches!(
        probe.phase,
        Some(PairProbePhase::Unwind { current: None })
    ));
    assert!(probe.stack.is_empty());
    assert_eq!(service.frame().rows_in, 6_u64.into());
}
