//! Verify select shape derivation, candidate scanning, and seed projection matching.
use super::interface::CandidateRows as _;
use super::interface::SelectExecution as _;
use super::service::open_candidates;
use crate::compare::service::CompareService;
use crate::compare::types::{
    Comparator, ExpressionColumn, PlanExpression, RowComparison, SourceAlias,
};
use crate::kernels::concepts::binding::interface::KernelPrepare as _;
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::kernels::service::KernelsService;
use crate::operator_catalog::collections::operators::select::types::{Candidates, SelectArguments};
use crate::operator_catalog::concepts::projection_shape::interface::ProjectionShape as _;
use crate::operator_catalog::concepts::seed_binding::interface::SeedBinding as _;
use crate::operator_catalog::types::{
    CountMark, OperatorCall, ProbeMark, RowCondition, SelectSource, SelectedColumns,
};
use crate::prepare::types::{PlanInput, PlanNodeId};
use crate::test_tables::TestTable;
use crate::test_worker;
use instrumentation::Off;
use ryo_symbols::FrozenDictionary;
use ryo_symbols::{Dictionaries as _, DictionaryFactory};
use ryo_table::{CellKind, RowHit, Shape, ShapeColumn};

#[test]
fn derives_projected_shape_scans_candidates_and_recognizes_seed_join() {
    let left_shape = Shape::from(vec![ShapeColumn {
        name: String::from("a").into(),
        kind: CellKind::Node,
    }]);
    let right_shape = Shape::from(vec![
        ShapeColumn {
            name: String::from("from").into(),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: String::from("to").into(),
            kind: CellKind::Node,
        },
    ]);
    let args = SelectArguments {
        sources: vec![
            SelectSource {
                step: 0.into(),
                alias: SourceAlias::Unwritten,
            },
            SelectSource {
                step: 1.into(),
                alias: SourceAlias::Unwritten,
            },
        ],
        condition: RowCondition::Tested(
            PlanExpression::Compare(RowComparison {
                comparator: Comparator::Equal,
                left: Box::new(PlanExpression::Column(ExpressionColumn {
                    alias: SourceAlias::Unwritten,
                    column: String::from("a").into(),
                })),
                right: Box::new(PlanExpression::Column(ExpressionColumn {
                    alias: SourceAlias::Unwritten,
                    column: String::from("from").into(),
                })),
            })
            .into(),
        ),
        columns: SelectedColumns::All,
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    };
    let shape = args
        .projected(&[&left_shape, &right_shape])
        .expect("projected shape");
    assert_eq!(ryo_table::table::service::columns(&shape).len(), 3);

    let mut symbols = DictionaryFactory::new(Off).layer(&FrozenDictionary::default());
    let kernels = KernelsService::new(
        &crate::OperatorCatalogService::new(crate::OperatorItems::all(), Off),
        CompareService::new(crate::FunctionItems::all(), Off),
        ryo_operators::SelectExecutionService::new(Off),
        Off,
    );
    let call = OperatorCall::Select(args.clone());
    let left = TestTable::from_rows(&left_shape, &[&[1], &[2]]);
    let right = TestTable::from_rows(&right_shape, &[&[2, 9]]);
    let work = test_worker::restore(
        &call,
        [PlanInput::Relation(0.into()), PlanInput::Relation(1.into())],
        &[left_shape.clone(), right_shape.clone()],
        vec![left.clone(), right.clone()],
        Off,
    )
    .expect("select program prepares");
    let step = kernels
        .prepare(
            &work.plan,
            PlanNodeId::from(0),
            &[&left_shape, &right_shape],
            &[],
            &mut symbols,
        )
        .expect("selection prepares");
    let BoundOperation::Select(selection) = &step.as_ref().data else {
        panic!("expected select binding");
    };
    assert!(selection.seed_projection(&args).is_some());

    let inputs = [left.reader(), right.reader()];
    let mut scan = open_candidates(
        &Candidates::Pair {
            left: 0.into(),
            right: 0.into(),
        },
        &ProbeMark::Unmarked,
        &inputs,
    )
    .expect("open scan");
    let mut visited = Vec::new();
    let mut hit = RowHit::Miss;
    while let Some(rows) = scan.next_candidate(hit).expect("candidate scan") {
        visited.push(rows.to_vec());
        hit = RowHit::Hit;
    }
    assert_eq!(visited, vec![vec![1.into(), 0.into()]]);
}

#[test]
fn multi_conjunct_planning_skips_file_key_and_drives_smaller_side() {
    use super::interface::SelectWorker as _;
    use super::service::pair_direction;
    use super::types::PairDirection;
    use crate::compare::types::{Membership, Scalar};
    let kit = instrumentation::recording::Recorder::default();
    let kernels = test_worker::kernels(kit.clone());

    let file_eq = Scalar::Compare(
        Comparator::Equal,
        Box::new(Scalar::Column(0.into(), 0.into(), CellKind::File)),
        Box::new(Scalar::Column(1.into(), 0.into(), CellKind::File)),
    );
    let node_eq = Scalar::Compare(
        Comparator::Equal,
        Box::new(Scalar::Column(0.into(), 1.into(), CellKind::Node)),
        Box::new(Scalar::Column(1.into(), 2.into(), CellKind::Node)),
    );
    let filter = || {
        Scalar::Compare(
            Comparator::Greater,
            Box::new(Scalar::Column(0.into(), 2.into(), CellKind::Number)),
            Box::new(Scalar::Value(CellKind::Number, 10.into())),
        )
    };
    // Leftmost conjunct is a filter, second is File equality, third is Node equality:
    // planner must flatten all conjuncts and pick Node equality over File equality.
    let condition = Scalar::And(
        Box::new(Scalar::And(Box::new(filter()), Box::new(file_eq))),
        Box::new(node_eq),
    );
    assert!(matches!(
        kernels.select_execution().plan_candidates(&condition, 2.into()),
        Candidates::Pair { left, right } if left == 1.into() && right == 2.into()
    ));

    // Single-source multi-conjunct: non-leftmost Member and non-File Literal preferred over File.
    let single_file = Scalar::Compare(
        Comparator::Equal,
        Box::new(Scalar::Column(0.into(), 0.into(), CellKind::File)),
        Box::new(Scalar::Value(CellKind::File, 0.into())),
    );
    let single_member = Scalar::MemberSet(
        Box::new(Scalar::Column(0.into(), 1.into(), CellKind::Symbol)),
        CellKind::Symbol,
        crate::compare::service::build_symbol_set(&[5.into(), 9.into()]),
        Membership::Inside,
    );
    let single_cond = Scalar::And(
        Box::new(Scalar::And(Box::new(filter()), Box::new(single_file))),
        Box::new(single_member),
    );
    assert!(matches!(
        kernels.select_execution().plan_candidates(&single_cond, 1.into()),
        Candidates::Member { column, keys }
            if column == 1.into()
                && keys.as_ref()
                    == [
                        crate::compare::types::LiteralWord(5),
                        crate::compare::types::LiteralWord(9)
                    ]
    ));

    assert!(matches!(
        kernels
            .select_execution()
            .plan_candidates(&single_cond, 3.into()),
        Candidates::All
    ));
    let literal = Scalar::Compare(
        Comparator::Equal,
        Box::new(Scalar::Column(0.into(), 0.into(), CellKind::Number)),
        Box::new(Scalar::Value(CellKind::Number, 9.into())),
    );
    assert!(matches!(
        kernels.select_execution().plan_candidates(&literal, 1.into()),
        Candidates::Literal { column, key } if column == 0.into() && key == 9.into()
    ));
    let snapshot = kit.snapshot().expect("all candidate decisions closed");
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::operator_catalog::concepts::select_execution::service::plan_candidates"];
    assert_eq!(point.calls, 4);
    for outcome in ["All", "Literal", "Member", "Pair"] {
        assert_eq!(point.outcomes[outcome], 1);
    }

    // Smaller-side drive: rhs (1 row) < lhs (3 rows) drives Reversed for Unmarked,
    // while Probed(1) stays Forward.
    let shape = Shape::from(vec![ShapeColumn {
        name: String::from("id").into(),
        kind: CellKind::Node,
    }]);
    let big = TestTable::from_rows(&shape, &[&[1], &[2], &[3]]);
    let small = TestTable::from_rows(&shape, &[&[2]]);
    let inputs = [big.reader(), small.reader()];
    let pair = Candidates::Pair {
        left: 0.into(),
        right: 0.into(),
    };
    let unmarked = open_candidates(&pair, &ProbeMark::Unmarked, &inputs).expect("unmarked scan");
    assert_eq!(pair_direction(&unmarked), Some(PairDirection::Reversed));
    let probed =
        open_candidates(&pair, &ProbeMark::Probed(1.into()), &inputs).expect("probed scan");
    assert_eq!(pair_direction(&probed), Some(PairDirection::Forward));
}

/// A deliberately conservative planner whose input reader reports a failure.
#[derive(Clone)]
struct UnavailableScan;

impl super::interface::SelectExecution for UnavailableScan {
    type Scan<'a, S>
        = super::types::CandidateScan<'a, S>
    where
        S: ryo_table::TableRead + 'a;

    fn plan_candidates(
        &self,
        condition: &crate::compare::types::Scalar,
        sources: ryo_table::Count,
    ) -> Candidates {
        assert_eq!(usize::from(sources), 1);
        assert!(matches!(
            condition,
            crate::compare::types::Scalar::Compare(Comparator::Equal, ..)
        ));
        Candidates::All
    }

    fn open_candidates<'a, S>(
        &self,
        candidates: &Candidates,
        probe: &ProbeMark,
        inputs: &'a [S],
        reaches: [ryo_table::KeyReach; 2],
        phase: crate::kernels::concepts::band::schema::PairPhase,
    ) -> Result<super::types::CandidateScan<'a, S>, crate::OperatorFault>
    where
        S: ryo_table::TableRead,
    {
        assert!(matches!(candidates, Candidates::All));
        assert!(matches!(probe, ProbeMark::Unmarked));
        assert_eq!(inputs.len(), 1);
        assert_eq!(reaches[0], ryo_table::KeyReach::EveryPiece);
        assert!(!matches!(
            phase,
            crate::kernels::concepts::band::schema::PairPhase::CrossFile
        ));
        Err(crate::OperatorFault::NotRun)
    }
}

#[test]
fn kernel_uses_the_configured_plan_and_propagates_its_scan_failure() {
    use crate::{PlanConstant, PlanNumber, Prepare as _, Run as _};
    let shape = Shape::from(vec![ShapeColumn {
        name: "key".to_owned().into(),
        kind: CellKind::Number,
    }]);
    let call = OperatorCall::Select(SelectArguments {
        sources: vec![SelectSource {
            step: 0.into(),
            alias: SourceAlias::Unwritten,
        }],
        columns: SelectedColumns::All,
        condition: RowCondition::Tested(
            PlanExpression::Compare(RowComparison {
                comparator: Comparator::Equal,
                left: Box::new(PlanExpression::Column(ExpressionColumn {
                    alias: SourceAlias::Unwritten,
                    column: "key".to_owned().into(),
                })),
                right: Box::new(PlanExpression::Literal(PlanConstant::Number(
                    PlanNumber::Whole(7_i64.into()),
                ))),
            })
            .into(),
        ),
        count: CountMark::Unmarked,
        probe: ProbeMark::Unmarked,
    });
    let inputs = [PlanInput::Relation(0.into())];
    let mut work = test_worker::restore(
        &call,
        inputs,
        std::slice::from_ref(&shape),
        vec![TestTable::from_rows(&shape, &[&[7], &[8]])],
        Off,
    )
    .expect("ordinary selection");
    let chosen = |program: &crate::PreparedProgram| {
        let node = crate::prepare::service::bound_node(program, work.node);
        let BoundOperation::Select(selection) = &node
            .binding
            .as_ref()
            .expect("bound selection")
            .as_ref()
            .as_ref()
            .data
        else {
            panic!("selection expected")
        };
        selection.candidates.clone()
    };
    assert!(matches!(chosen(&work.plan), Candidates::Literal { .. }));
    let kernels = KernelsService::new(
        &crate::OperatorCatalogService::new(crate::OperatorItems::all(), Off),
        CompareService::new(crate::FunctionItems::all(), Off),
        UnavailableScan,
        Off,
    );
    let mut logical = crate::logical_program();
    crate::input(&mut logical, inputs[0], shape);
    let node = crate::node(
        &mut logical,
        crate::LogicalNode {
            call: &call,
            inputs: crate::PlanInputList(&inputs),
            scope: crate::StepScope::PerFile,
        },
    );
    let plan = crate::PrepareService::new(kernels.clone(), Off)
        .prepare(&logical, &[], &mut work.context.dictionary)
        .expect("substitute planner");
    assert!(matches!(chosen(&plan), Candidates::All));
    let runner = crate::RunService::new(
        kernels,
        crate::StopsService::new(crate::FunctionItems::all(), Off),
        Off,
    );
    assert!(matches!(
        runner.run(
            &plan,
            node,
            &mut work.worker,
            &mut work.input,
            &mut work.context
        ),
        Err(crate::OperatorFault::NotRun)
    ));
}
