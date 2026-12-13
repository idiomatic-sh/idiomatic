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
        crate::SelectExecutionService::new(Off),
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

/// Both variants use the full predicate even when an index would be available.
#[derive(Clone)]
enum FullScan {
    Available(
        crate::SelectExecutionService<Off>,
        std::sync::Arc<std::sync::atomic::AtomicUsize>,
    ),
    Unavailable,
}

impl super::interface::SelectExecution for FullScan {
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
        match self {
            Self::Unavailable => Err(crate::OperatorFault::NotRun),
            Self::Available(scanner, count) => {
                let _prior = count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                scanner.open_candidates(candidates, probe, inputs, reaches, phase)
            }
        }
    }
}

fn run_substitute(policy: FullScan) -> Result<Vec<Vec<u64>>, crate::OperatorFault> {
    use crate::run::interface::WorkerResults as _;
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
        policy,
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
    runner.run(
        &plan,
        node,
        &mut work.worker,
        &mut work.input,
        &mut work.context,
    )?;
    let crate::NodeTable::Materialized(table) = work.worker.table(node) else {
        panic!("matching row expected")
    };
    Ok(table.rows_as_words())
}

#[test]
fn kernel_uses_the_configured_plan_and_propagates_its_scan_failure() {
    assert!(matches!(
        run_substitute(FullScan::Unavailable),
        Err(crate::OperatorFault::NotRun)
    ));
}

#[test]
fn configured_full_scan_rechecks_the_predicate_before_emitting_rows() {
    let calls = std::sync::Arc::<std::sync::atomic::AtomicUsize>::default();
    let rows = run_substitute(FullScan::Available(
        crate::SelectExecutionService::new(Off),
        std::sync::Arc::clone(&calls),
    ))
    .expect("full scan");
    assert_eq!(calls.load(std::sync::atomic::Ordering::Relaxed), 1);
    assert_eq!(rows, [vec![7]]);
}

#[test]
fn cross_file_pair_scan_uses_the_partner_reach_in_both_directions() {
    use super::types::{CandidateScan, PairDirection};
    use crate::kernels::concepts::band::schema::PairPhase;
    use ryo_table::KeyReach::{EveryPiece, FilePieces};
    let scanner = crate::SelectExecutionService::new(Off);
    let shape = Shape::from(vec![ShapeColumn {
        name: "key".to_owned().into(),
        kind: CellKind::Number,
    }]);
    let keys: Vec<_> = (0..10_u64).map(|i| [i]).collect();
    let table = TestTable::from_rows(
        &shape,
        &keys.iter().map(<[u64; 1]>::as_slice).collect::<Vec<_>>(),
    );
    let inputs = [table.reader(), table.reader()];
    let plan = Candidates::Pair {
        left: 0.into(),
        right: 0.into(),
    };
    for (partner, direction, reaches) in [
        (1_usize, PairDirection::Forward, [EveryPiece, FilePieces]),
        (0, PairDirection::Reversed, [FilePieces, EveryPiece]),
    ] {
        let probe = ProbeMark::Probed(partner.into());
        let mut scan = scanner
            .open_candidates(&plan, &probe, &inputs, reaches, PairPhase::CrossFile)
            .expect("piece-aware pair");
        assert!(
            matches!(&scan,CandidateScan::MatchingPair{direction:actual,..} if *actual==direction)
        );
        for ordinal in 0..10_u32 {
            assert_eq!(
                scan.next_candidate(RowHit::Hit).expect("candidate"),
                Some([ordinal.into(), ordinal.into()].as_slice())
            );
        }
        assert_eq!(scan.next_candidate(RowHit::Hit).expect("end"), None);
        let ordinary = scanner
            .open_candidates(
                &plan,
                &probe,
                &inputs,
                [EveryPiece; 2],
                PairPhase::CrossFile,
            )
            .expect("ordinary pair");
        assert!(matches!(ordinary, CandidateScan::Pair { .. }));
    }
}

#[test]
fn tiny_translated_pair_uses_linear_scan_only_across_files() {
    use super::types::CandidateScan;
    use crate::kernels::concepts::band::schema::PairPhase;
    let scanner = crate::SelectExecutionService::new(Off);
    let shape = Shape::from(vec![ShapeColumn {
        name: "key".to_owned().into(),
        kind: CellKind::Number,
    }]);
    let left = TestTable::from_rows(&shape, &[&[3]]);
    let right = TestTable::from_rows(&shape, &[&[5], &[3]]);
    let inputs = [left.reader(), right.reader()];
    let plan = Candidates::Pair {
        left: 0.into(),
        right: 0.into(),
    };
    for phase in [PairPhase::CrossFile, PairPhase::SingleFile] {
        let mut scan = scanner
            .open_candidates(
                &plan,
                &ProbeMark::Unmarked,
                &inputs,
                [ryo_table::KeyReach::EveryPiece; 2],
                phase,
            )
            .expect("translated pair");
        assert!(matches!(
            (phase, &scan),
            (PairPhase::CrossFile, CandidateScan::LinearPair { .. })
                | (PairPhase::SingleFile, CandidateScan::Pair { .. })
        ));
        assert_eq!(
            scan.next_candidate(RowHit::Miss).expect("match"),
            Some([0.into(), 1.into()].as_slice())
        );
        assert_eq!(scan.next_candidate(RowHit::Hit).expect("end"), None);
    }
}
