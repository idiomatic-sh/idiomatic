//! Verify select shape derivation, candidate scanning, and seed projection matching.
use super::interface::SelectExecutionServicePort as _;
use super::service;
use super::service::{PairDirection, pair_direction, seed_projection};
use crate::compare::service::CompareService;
use crate::compare::types::{
    Comparator, ExpressionColumn, LiteralWord, Membership, PlanExpression, RowComparison, Scalar,
    SourceAlias, SymbolSet,
};
use crate::kernel_prepare::interface::KernelPrepareServicePort as _;
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::kernels::service::KernelsService;
use crate::operands::types::{CountMark, ProbeMark, RowCondition, SelectSource, SelectedColumns};
use crate::operator_catalog::collections::operators::select::types::Candidates;
use crate::operator_catalog::types::{OperatorCall, SelectArguments};
use crate::prepare::types::PlanInput;
use crate::steps::types::PlanNodeId;
use crate::test_tables::TestTable;
use crate::{FunctionItems, OperatorCatalogService, OperatorItems, test_worker};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, RowHit, ShapeColumn};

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
    let shape = service::projected(&args, &[&left_shape, &right_shape]).expect("projected shape");
    assert_eq!(shape.as_ref().len(), 3);

    let mut symbols = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let kernels = KernelsService::new(
        &OperatorCatalogService::new(OperatorItems::all(), Off),
        CompareService::new(FunctionItems::all(), Off),
        ryo_symbols::factory::new(Off),
        Off,
        crate::kernels::concepts::select::factory::new(Off),
        crate::kernels::concepts::select_uniqueness::factory::new(Off),
    );
    let call = OperatorCall::Select(args.clone());
    let left = TestTable::from_rows(&left_shape, &[&[1], &[2]]);
    let right = TestTable::from_rows(&right_shape, &[&[2, 9]]);
    let work = test_worker::restore(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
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
    assert!(seed_projection(selection, &args).is_some());

    let inputs = [left.reader(), right.reader()];
    let mut scan = service::open_candidates(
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
    while let Some(rows) = service::next_candidate(&mut scan, hit).expect("candidate scan") {
        visited.push(rows.to_vec());
        hit = RowHit::Hit;
    }
    assert_eq!(visited, vec![vec![1.into(), 0.into()]]);
}

#[test]
fn multi_conjunct_planning_skips_file_key_and_drives_smaller_side() {
    let kit = Recorder::default();
    let kernels = test_worker::kernels(ryo_symbols::factory::new(Off), kit.clone());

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
        kernels.plan_candidates(&condition, 2.into()),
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
        [5, 9].into_iter().map(LiteralWord).collect::<SymbolSet>(),
        Membership::Inside,
    );
    let single_cond = Scalar::And(
        Box::new(Scalar::And(Box::new(filter()), Box::new(single_file))),
        Box::new(single_member),
    );
    assert!(matches!(
        kernels.plan_candidates(&single_cond, 1.into()),
        Candidates::Member { column, keys }
            if column == 1.into()
                && keys.as_ref()
                    == [
                        LiteralWord(5),
                        LiteralWord(9)
                    ]
    ));

    assert!(matches!(
        kernels.plan_candidates(&single_cond, 3.into()),
        Candidates::All
    ));
    let literal = Scalar::Compare(
        Comparator::Equal,
        Box::new(Scalar::Column(0.into(), 0.into(), CellKind::Number)),
        Box::new(Scalar::Value(CellKind::Number, 9.into())),
    );
    assert!(matches!(
        kernels.plan_candidates(&literal, 1.into()),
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
    let unmarked =
        service::open_candidates(&pair, &ProbeMark::Unmarked, &inputs).expect("unmarked scan");
    assert_eq!(pair_direction(&unmarked), Some(PairDirection::Reversed));
    let probed = service::open_candidates(&pair, &ProbeMark::Probed(1.into()), &inputs)
        .expect("probed scan");
    assert_eq!(pair_direction(&probed), Some(PairDirection::Forward));
}
