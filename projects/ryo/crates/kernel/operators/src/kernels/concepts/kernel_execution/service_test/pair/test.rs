//! Pair dispatch joins only the shared key and publishes it once.
use crate::compare::types::{
    Comparator, ExpressionColumn, PlanExpression, RowComparison, Scalar, SourceAlias,
};
use crate::kernels::concepts::band::schema::PairPhase;
use crate::kernels::concepts::execute::schema::{
    KernelMode, KernelProgress, PairDescent, PairPartner, PairProbeOutcome, PairProbeSlot,
    PairProbeState, PrimaryBucket, RestrictedSelectFrame, SelectPairState,
};
use crate::kernels::concepts::kernel_dispatch::interface::KernelDispatchServicePort;
use crate::kernels::concepts::kernel_execution::interface::KernelExecutionServicePort;
use crate::kernels::concepts::keyed::schema::PendingPairFrame;
use crate::kernels::concepts::keyed::schema::{PairProbePhase, SelectedKey};
use crate::kernels::concepts::partner_descent::interface::PartnerDescentServicePort;
use crate::kernels::concepts::partner_probe::interface::PartnerProbeServicePort;
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::kernels::concepts::selection_scan::types::SelectSpec;
use crate::kernels::service_test;
use crate::operands::types::NullKeyPolicy;
use crate::operands::types::{
    CountMark, ProbeMark, RowCondition, SelectItem, SelectSource, SelectedColumns,
};
use crate::operator_catalog::collections::operators::select::types::ProjectedColumn;
use crate::operator_catalog::collections::operators::select::types::{
    Candidates, Multiplicity, Selection,
};
use crate::operator_catalog::errors::InvalidPatternFault;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::{OperatorCall, SelectArguments};
use crate::prepare::types::PlanInput;
use crate::run::types::{NodeTable, TableHandle};
use crate::test_tables::{Store, TestTable};
use crate::test_worker;
use instrumentation::Off;
use ryo_table::table::types::{CellKind, KeyReach};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use std::cell::OnceCell;
use std::fmt::{Debug, Formatter, Result as FmtResult};
use std::sync::Arc;

impl PartialEq for PairPartner<'_, Store> {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (
                Self::Ready { reader, bucket },
                Self::Ready {
                    reader: source,
                    bucket: key,
                },
            ) => reader == source && bucket == key,
            (Self::Suspend(left), Self::Suspend(right)) => left == right,
            _ => false,
        }
    }
}

impl Debug for PairPartner<'_, Store> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        match self {
            Self::Ready { reader, bucket } => f
                .debug_struct("Ready")
                .field("reader", reader)
                .field("bucket", bucket)
                .finish(),
            Self::Suspend(progress) => f.debug_tuple("Suspend").field(progress).finish(),
        }
    }
}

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
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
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
    let kept = work.input.tables[0].clone();
    let partner = work.input.tables[1].clone();
    let slots = [const { OnceCell::new() }; 2];
    let mut frame = super::super::evaluation(&mut work, &slots);
    let owner = service_test::worker(crate::kernel_fixture::symbols(Off), Off);
    check(
        &mut super::super::super::interface_test::open(&owner, &mut frame),
        &kept,
        &partner,
    );
}

fn check<'scope, 'r>(
    service: &mut (
             impl KernelExecutionServicePort<'scope, 'r, Store = Store>
             + KernelDispatchServicePort<'r, Store, Off>
             + PartnerDescentServicePort<'r, Store>
             + PartnerProbeServicePort<'r, Store, Off>
         ),
    kept: &'r TestTable,
    partner: &'r TestTable,
) {
    let frame = service.frame();
    let node = &frame.program.as_ref()[frame.node];
    let step = node.binding.as_deref().unwrap();
    let OperatorCall::Select(args) = &node.call else {
        panic!("expected select")
    };
    let BoundOperation::Select(select) = &step.0.data else {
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
    restricted_join(service, kept, partner);
    resume(service, kept, partner);
}

fn restricted_join<'scope, 'r>(
    service: &mut (
             impl KernelExecutionServicePort<'scope, 'r, Store = Store>
             + PartnerDescentServicePort<'r, Store>
         ),
    kept: &TestTable,
    partner: &TestTable,
) {
    let frame = service.frame();
    let node = &frame.program.as_ref()[frame.node];
    let step = node.binding.as_deref().unwrap();
    let OperatorCall::Select(args) = &node.call else {
        panic!("expected select")
    };
    let BoundOperation::Select(select) = &step.0.data else {
        panic!("expected a bound select")
    };
    let owner = frame.node;
    let restricted = RestrictedSelectFrame {
        id: owner,
        node,
        args,
        other_source: 1.into(),
    };
    let expected = || TestTable::from_rows(&node.shape, &[&[8]]);
    let spec = SelectSpec {
        select,
        args,
        bucketed: [None; 2],
        phase: PairPhase::SingleFile,
        reaches: [KeyReach::EveryPiece; 2],
    };
    let rejected = Selection {
        admission: None,
        candidates: Candidates::All,
        multiplicity: Multiplicity::All,
        values: vec![Scalar::Column(0.into(), 0.into(), CellKind::Number)],
        condition: Scalar::RejectedPattern(
            "[".to_owned().into(),
            Arc::new("unclosed class".to_owned().into()),
            vec![],
        ),
        plan: Arc::default(),
    };
    assert_eq!(
        service.run_restricted_pair_table(
            restricted,
            SelectSpec {
                select: &rejected,
                ..spec
            },
            kept,
            Some(partner)
        ),
        Err(OperatorFault::InvalidPattern(Box::new(
            InvalidPatternFault {
                pattern: "[".to_owned().into(),
                reason: "unclosed class".to_owned().into(),
            }
        )))
    );
    assert_eq!(
        service.run_restricted_pair_table(restricted, spec, kept, Some(partner)),
        Ok(expected())
    );
    assert_eq!(
        service.unwind_pair_select(
            RestrictedSelectFrame {
                other_source: 2.into(),
                ..restricted
            },
            kept.clone(),
            None
        ),
        Err(OperatorFault::MissingInput)
    );
    assert_eq!(
        service.unwind_pair_select(restricted, kept.clone(), None),
        Ok(expected())
    );
    assert_eq!(
        service.unwind_pair_select(restricted, kept.clone(), Some(partner.clone())),
        Ok(expected())
    );
}
fn resume<'scope, 'r>(
    service: &mut (
             impl KernelExecutionServicePort<'scope, 'r, Store = Store>
             + KernelDispatchServicePort<'r, Store, Off>
             + PartnerProbeServicePort<'r, Store, Off>
         ),
    kept: &'r TestTable,
    partner: &'r TestTable,
) {
    let frame = service.frame();
    let node = &frame.program.as_ref()[frame.node];
    let step = node.binding.as_deref().unwrap();
    let OperatorCall::Select(args) = &node.call else {
        panic!("expected select")
    };
    let BoundOperation::Select(select) = &step.0.data else {
        panic!("expected a bound select")
    };
    let owner = frame.node;
    // Resume an unfinished select with a stale companion ordinal. The fault must
    // retain the pending frame so abort can release the filtered source.
    let owners = Arc::strong_count(kept.as_ref());
    let broken = || {
        Box::new(PairProbeState {
            phase: Some(PairProbePhase::Unwind { current: None }),
            stack: vec![PendingPairFrame::Select {
                id: owner,
                node,
                args,
                other_source: 2.into(),
                filtered_source: kept.clone(),
            }],
        })
    };
    let with_probe = |probe| {
        KernelMode::SelectPair(SelectPairState {
            partner: 1.into(),
            primary_bucket: PrimaryBucket::Unbucketed,
            probe: PairProbeSlot::Active(probe),
        })
    };
    let mut state = super::super::pending();
    state.mode = with_probe(broken());
    assert_eq!(
        service.try_select_pair_probe(node, select, 1.into(), 0.into(), &mut state),
        Err(OperatorFault::MissingInput)
    );
    assert!(matches!(
        &state.mode,
        KernelMode::SelectPair(SelectPairState {
            probe: PairProbeSlot::Active(probe),
            ..
        }) if probe.stack.len() == 1
    ));
    assert_eq!(Arc::strong_count(kept.as_ref()), owners + 1);
    service.abort_kernel(state);
    assert_eq!(Arc::strong_count(kept.as_ref()), owners);
    state = super::super::pending();
    assert_eq!(
        service.try_select_pair_probe(node, select, 1.into(), 0.into(), &mut state),
        Ok(PairProbeOutcome::Fallback)
    );
    state.mode = with_probe(broken());
    service.frame().primary_reader = Some(kept.reader());
    assert_eq!(
        service.resolve_pair_partner(node, select, 1.into(), &mut state),
        Err(OperatorFault::MissingInput)
    );
    assert!(matches!(
        &state.mode,
        KernelMode::SelectPair(SelectPairState {
            probe: PairProbeSlot::Active(probe),
            ..
        }) if probe.stack.len() == 1
    ));
    assert_eq!(Arc::strong_count(kept.as_ref()), owners + 1);
    service.abort_kernel(state);
    assert_eq!(Arc::strong_count(kept.as_ref()), owners);
    state = super::super::pending();
    state.mode = with_probe(Box::new(PairProbeState {
        phase: Some(PairProbePhase::Unwind {
            current: Some(partner.clone()),
        }),
        stack: vec![],
    }));
    service.frame().primary_reader = Some(kept.reader());
    assert_eq!(
        service.resolve_pair_partner(node, select, 1.into(), &mut state),
        Ok(PairPartner::Ready {
            reader: partner.reader(),
            bucket: None
        })
    );
    assert!(matches!(
        state.mode,
        KernelMode::SelectPair(SelectPairState {
            probe: PairProbeSlot::Idle,
            ..
        })
    ));
}
