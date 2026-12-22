//! Verify select shape derivation, candidate scanning, and seed projection matching.
use super::interface::SelectExecutionServicePort;
use super::schema::{
    ColumnPredicate, Conjuncts, ProjectionKey, ScoredCandidate, SeedJoin, SeedProjection,
    SourcePredicate,
};
use super::schema::{ColumnWordsMatch, Fallibility, SourceMask};
use crate::compare::schema::WorkerFork;
use crate::compare::types::BoundComparison;
use crate::compare::types::{
    Comparator, ExpressionColumn, Function, LiteralWord, Membership, PlanExpression, RowComparison,
    Scalar, SourceAlias, SymbolSet,
};
use crate::kernel_prepare::interface::KernelPrepareServicePort as _;
use crate::kernel_prepare::types::{BuiltStep, PreparedStep};
use crate::kernels::concepts::band::schema::PairPhase;
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::operands::types::{CountMark, ProbeMark, RowCondition, SelectSource, SelectedColumns};
use crate::operator_catalog::collections::operators::select::types::Candidates;
use crate::operator_catalog::collections::operators::select::types::{ProjectedColumn, Selection};
use crate::operator_catalog::concepts::candidate_cursor::interface::CandidateRowsServicePort;
use crate::operator_catalog::concepts::candidate_cursor::schema::{CandidatePlan, CandidateStep};
use crate::operator_catalog::concepts::candidate_cursor::service_test as cursor_tests;
use crate::operator_catalog::interface::OperatorCatalogServicePort as _;
use crate::operator_catalog::types::{OperatorCall, OperatorName, SelectArguments};
use crate::prepare::types::PlanInput;
use crate::run::interface::RunServicePort as _;
use crate::run::service_test::Calls;
use crate::steps::types::PlanNodeId;
use crate::test_tables::TestTable;
use crate::test_worker;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::KeyReach;
use ryo_table::table::types::{CellKind, RowHit, RowNumber, ShapeColumn};
use ryo_table::table_read::interface::TableReadServicePort;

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
    let call = OperatorCall::Select(args.clone());
    let shape = test_worker::operator_catalog(Off)
        .shape(&call, &[&left_shape, &right_shape])
        .expect("projected shape");
    assert_eq!(shape.as_ref().len(), 3);

    let mut symbols = crate::kernel_fixture::symbols(Off).layer(&FrozenDictionary::default());
    let kernels = crate::test_kernels::worker(crate::kernel_fixture::symbols(Off), Off);
    let left = TestTable::from_rows(&left_shape, &[&[1], &[2]]);
    let right = TestTable::from_rows(&right_shape, &[&[2, 9]]);
    let mut work = test_worker::restore(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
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
    check_recipe(&step, &args);
    let _output = test_worker::execute(&mut work).expect("execute the seeded selection");
    assert_eq!(work.worker.frame().scratch.answers.matchers.len(), 0);

    let inputs = [left.reader(), right.reader()];
    check_inputs(inputs.as_slice());
}

fn check_recipe(step: &PreparedStep, args: &SelectArguments) {
    let BoundOperation::Select(selection) = &step.0.data else {
        panic!("expected select binding");
    };
    let unrelated = BuiltStep::from((OperatorName::Extend, BoundOperation::Read)).0;
    assert!(Option::<SeedProjection<'_>>::from(SeedJoin(&unrelated, args)).is_none());
    let projection =
        Option::<SeedProjection<'_>>::from(SeedJoin(step, args)).expect("seed equality");
    assert_eq!(projection.key, 0.into());
    assert_eq!(projection.residual, None);
    assert_eq!(projection.terms.len(), 3);
    assert!(matches!(
        &selection.condition,
        Scalar::Compare(Comparator::Equal, ..)
    ));
    assert!(Option::<&BoundComparison>::from(selection).is_none());
    let copy = Selection::from(WorkerFork(selection));
    assert!(Option::<&BoundComparison>::from(&copy).is_none());
    let last = Option::<ProjectedColumn>::from(ProjectionKey(&copy, 2.into()))
        .expect("destination column");
    assert_eq!((last.source, last.column), (1.into(), 1.into()));
}

fn check_inputs<S>(inputs: &[S])
where
    S: TableReadServicePort,
{
    let cursors = crate::operator_catalog::concepts::candidate_cursor::factory::new(Off);
    let pair = Candidates::Pair {
        left: 0.into(),
        right: 0.into(),
    };
    let mut scan = cursor_tests::open_cursor(
        &cursors,
        inputs,
        CandidatePlan {
            candidates: &pair,
            probe: &ProbeMark::Unmarked,
            reaches: [KeyReach::EveryPiece; 2],
            phase: PairPhase::SingleFile,
        },
    )
    .expect("open scan");
    assert_eq!(visited_rows(&mut scan), vec![vec![1.into(), 0.into()]]);
}

fn visited_rows(scan: &mut impl CandidateRowsServicePort) -> Vec<Vec<RowNumber>> {
    let mut visited = Vec::new();
    let mut hit = RowHit::Miss;
    while let CandidateStep::Tuple(rows) = scan.next_candidate(hit) {
        visited.push(rows.to_vec());
        hit = RowHit::Hit;
    }
    visited
}

fn check(service: &impl SelectExecutionServicePort) {
    let functions = crate::scalar_selection::factory::new(Off);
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
    let symbols = crate::kernel_fixture::symbols(Off).layer(&FrozenDictionary::default());
    assert_eq!(
        service.plan_candidates((&condition, &functions).into(), 2.into(), &symbols),
        Candidates::Pair {
            left: 1.into(),
            right: 2.into()
        }
    );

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
    assert_eq!(
        service.plan_candidates((&single_cond, &functions).into(), 1.into(), &symbols),
        Candidates::Member {
            column: 1.into(),
            keys: [LiteralWord(5), LiteralWord(9)].into()
        }
    );

    assert_eq!(
        service.plan_candidates((&single_cond, &functions).into(), 3.into(), &symbols),
        Candidates::All
    );
    let literal = Scalar::Compare(
        Comparator::Equal,
        Box::new(Scalar::Column(0.into(), 0.into(), CellKind::Number)),
        Box::new(Scalar::Value(CellKind::Number, 9.into())),
    );
    assert_eq!(
        service.plan_candidates((&literal, &functions).into(), 1.into(), &symbols),
        Candidates::Literal {
            column: 0.into(),
            key: 9.into()
        }
    );
}

#[test]
fn multi_conjunct_planning_skips_file_key_and_drives_smaller_side() {
    let cursors = crate::operator_catalog::concepts::candidate_cursor::factory::new(Off);
    let kit = Recorder::default();
    check(&super::factory::new(kit.clone()));
    let snapshot = kit.snapshot().expect("all candidate decisions closed");
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::operator_catalog::concepts::select_execution::service::plan_candidates"];
    assert_eq!(point.calls, 4);
    for outcome in ["All", "Literal", "Member", "Pair"] {
        assert_eq!(point.outcomes[outcome], 1);
    }

    // Opposing key orders reveal which input drives the scan.
    let shape = Shape::from(vec![ShapeColumn {
        name: String::from("id").into(),
        kind: CellKind::Node,
    }]);
    let big = TestTable::from_rows(&shape, &[&[1], &[2], &[3]]);
    let small = TestTable::from_rows(&shape, &[&[3], &[1]]);
    let inputs = [big.reader(), small.reader()];
    let pair = Candidates::Pair {
        left: 0.into(),
        right: 0.into(),
    };
    let mut unmarked = cursor_tests::open_cursor(
        &cursors,
        &inputs,
        CandidatePlan {
            candidates: &pair,
            probe: &ProbeMark::Unmarked,
            reaches: [KeyReach::EveryPiece; 2],
            phase: PairPhase::SingleFile,
        },
    )
    .expect("unmarked scan");
    assert_eq!(
        visited_rows(&mut unmarked),
        vec![vec![2.into(), 0.into()], vec![0.into(), 1.into()]]
    );
    let mut probed = cursor_tests::open_cursor(
        &cursors,
        &inputs,
        CandidatePlan {
            candidates: &pair,
            probe: &ProbeMark::Probed(1.into()),
            reaches: [KeyReach::EveryPiece; 2],
            phase: PairPhase::SingleFile,
        },
    )
    .expect("probed scan");
    assert_eq!(
        visited_rows(&mut probed),
        vec![vec![0.into(), 1.into()], vec![2.into(), 0.into()]]
    );
}

fn check_terms(predicate: &Scalar) {
    let Conjuncts(terms) = Conjuncts::from(predicate);
    assert_eq!(terms.len(), 2);
    assert_eq!(Option::<SourceMask>::from(predicate), Some(SourceMask(1)));
    assert_eq!(Fallibility::from(predicate), Fallibility::Pure);
    assert!(Option::<ProjectedColumn>::from(predicate).is_none());
    assert!(matches!(
        ColumnWordsMatch::from(ColumnPredicate(terms[0], 0.into(), 1.into())),
        ColumnWordsMatch::Matched
    ));
    assert!(matches!(
        Option::<ScoredCandidate>::from(SourcePredicate(
            terms[1],
            0.into(),
            super::schema::EmptyFilter::None
        ))
        .map(|scored| scored.candidate),
        Some(Candidates::Member { .. })
    ));
    assert_eq!(
        Option::<Vec<_>>::from(ColumnPredicate(predicate, 0.into(), 1.into())),
        Some(vec![LiteralWord(5)])
    );
    assert_eq!(
        Option::<Vec<_>>::from(ColumnPredicate(predicate, 0.into(), 0.into())),
        None
    );
}

#[test]
fn membership_intersection_only_restricts_the_named_column() {
    let member = |values: [u64; 2]| {
        Scalar::MemberSet(
            Box::new(Scalar::Column(0.into(), 1.into(), CellKind::Symbol)),
            CellKind::Symbol,
            values.into_iter().map(LiteralWord).collect(),
            Membership::Inside,
        )
    };
    let predicate = Scalar::And(Box::new(member([5, 9])), Box::new(member([3, 5])));
    check_terms(&predicate);
}

#[test]
fn symbol_equality_cannot_restrict_candidates_by_raw_ids_at_bind_time() {
    let functions = crate::scalar_selection::factory::new(Off);
    let symbols = crate::kernel_fixture::symbols(Off).layer(&FrozenDictionary::default());
    let condition = Scalar::Compare(
        Comparator::Equal,
        Box::new(Scalar::Column(0.into(), 0.into(), CellKind::Symbol)),
        Box::new(Scalar::Column(1.into(), 0.into(), CellKind::Symbol)),
    );
    assert_eq!(
        super::factory::new(Off).plan_candidates(
            (&condition, &functions).into(),
            2.into(),
            &symbols
        ),
        Candidates::All
    );
}

#[test]
fn pure_calls_keep_later_index_constraints_eligible() {
    let selections = Recorder::default();
    let functions = crate::scalar_selection::factory::new(selections.clone());
    let service = super::factory::new(Off);
    let symbols = crate::kernel_fixture::symbols(Off).layer(&FrozenDictionary::default());
    let text = || Scalar::Column(0.into(), 0.into(), CellKind::Symbol);
    let lower = || Scalar::Call(Function::Lower, vec![text()]);
    for function in [
        Function::StartsWith,
        Function::EndsWith,
        Function::GlobAny,
        Function::NaturalLess,
    ] {
        let predicate = Scalar::Call(
            function,
            vec![
                Scalar::Call(Function::Concat, vec![lower(), text()]),
                text(),
            ],
        );
        let key = Scalar::Compare(
            Comparator::Equal,
            Box::new(Scalar::Column(0.into(), 2.into(), CellKind::Number)),
            Box::new(Scalar::Value(CellKind::Number, 9.into())),
        );
        let condition = Scalar::And(Box::new(predicate), Box::new(key));
        assert_eq!(Fallibility::from(&condition), Fallibility::Pure);
        assert_eq!(
            service.plan_candidates((&condition, &functions).into(), 1.into(), &symbols),
            Candidates::Literal {
                column: 2.into(),
                key: 9.into()
            }
        );
    }
    assert_eq!(
        selections,
        Calls("ryo_operators::scalar_selection::service::select", 0)
    );
    let pattern = Scalar::Call(Function::Matches, vec![text(), text()]);
    let nested = Scalar::Call(Function::Concat, vec![lower(), pattern]);
    assert_eq!(Fallibility::from(&nested), Fallibility::Fallible);
}

#[test]
fn only_constraints_before_a_fallible_call_can_limit_the_scan() {
    let functions = crate::scalar_selection::factory::new(Off);
    let service = super::factory::new(Off);
    let symbols = crate::kernel_fixture::symbols(Off).layer(&FrozenDictionary::default());
    let dynamic = || {
        Box::new(Scalar::Call(
            Function::Matches,
            vec![
                Scalar::Column(0.into(), 0.into(), CellKind::Symbol),
                Scalar::Column(0.into(), 1.into(), CellKind::Symbol),
            ],
        ))
    };
    let key = || {
        Box::new(Scalar::Compare(
            Comparator::Equal,
            Box::new(Scalar::Column(0.into(), 2.into(), CellKind::Number)),
            Box::new(Scalar::Value(CellKind::Number, 9.into())),
        ))
    };
    assert_eq!(
        service.plan_candidates(
            (&Scalar::And(dynamic(), key()), &functions).into(),
            1.into(),
            &symbols
        ),
        Candidates::All
    );
    assert_eq!(
        service.plan_candidates(
            (&Scalar::And(key(), dynamic()), &functions).into(),
            1.into(),
            &symbols
        ),
        Candidates::Literal {
            column: 2.into(),
            key: 9.into()
        }
    );
}
