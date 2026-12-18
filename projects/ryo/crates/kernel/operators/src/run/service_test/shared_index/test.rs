//! Matcher preparation and reuse across worker and file boundaries.
#![cfg(test)]
use crate::prepare::types::PreparedNode;
use crate::run::interface::RunServicePort;
use crate::run::service_test;
use crate::test_probes::FILES;
use crate::test_tables::{Store, TestTable};
use crate::test_worker::Work;
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use crate::{
    compare::types::ExpressionColumn, compare::types::Function, compare::types::FunctionCall,
    compare::types::PlanConstant, compare::types::PlanExpression, operands::types::RowCondition,
    operator_catalog::types::AntijoinArguments, operator_catalog::types::OperatorCall,
    operator_catalog::types::SelectArguments, prepare::types::PlanInput, run::types::FileBuffers,
    run::types::NodeRows, run::types::NodeTable, test_probes, test_streams,
    test_worker as run_factory,
};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes};
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use std::sync::Arc;

/// A projected text and a worker-local, prepared regex predicate.
fn matching_select(pattern: &str) -> SelectArguments {
    let OperatorCall::Select(mut select) = service_test::all_selected() else {
        panic!("fixture requires the registered Select")
    };
    select.condition = RowCondition::Tested(
        PlanExpression::Call(FunctionCall {
            function: Function::Matches,
            arguments: vec![
                PlanExpression::Column(ExpressionColumn {
                    alias: crate::compare::types::SourceAlias::Unwritten,
                    column: String::from("text").into(),
                }),
                PlanExpression::Literal(PlanConstant::Text(pattern.to_owned().into())),
            ],
        })
        .into(),
    );
    select
}
/// Prepare two input words with one genuine regex filter, keeping the original word IDs.
fn matching_files(
    pattern: &str,
    observer: Recorder,
) -> Work<
    impl TreeReadServicePort + use<>,
    impl InternServicePort + use<>,
    impl RunServicePort<Store> + use<>,
> {
    let fixture_words = crate::kernel_fixture::symbols(Off);
    let select = matching_select(pattern);
    let mut dictionary = fixture_words.layer(&FrozenDictionary::default());
    let first = u64::from(u32::from(
        fixture_words.intern(&mut dictionary, b"pine".as_slice().into()),
    ));
    let second = u64::from(u32::from(
        fixture_words.intern(&mut dictionary, b"ash".as_slice().into()),
    ));
    let shape = Shape::from(vec![ShapeColumn {
        name: String::from("text").into(),
        kind: CellKind::Symbol,
    }]);
    let source = TestTable::from_rows(&shape, &[&[first], &[second]]);
    run_factory::using_dictionary(
        run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[(
            &OperatorCall::Select(select),
            &[PlanInput::Relation(0.into())],
        )],
        &[shape],
        vec![source],
        observer,
        dictionary,
    )
    .unwrap()
}

#[test]
fn first_ask_records_as_build_139() {
    let recorder = Recorder::default();
    let mut work = matching_files("^a", recorder.clone());
    let prepared = || {
        recorder.snapshot().unwrap().threads[&std::thread::current().id()].points["operators.prepare.select"].calls
    };
    assert_eq!(prepared(), 1);
    for workers in 1..=6 {
        *work.worker.frame_mut() = FileBuffers::from(Store::<false>::default());
        for _file in 0_i32..2_i32 {
            let NodeTable::Materialized(matched) = run_factory::execute(&mut work).unwrap() else {
                panic!("expected one matched spelling")
            };
            let actual = matched.rows_as_words();
            assert_eq!(actual.len(), 1);
            let spelling: &[u8] = TextBytes::from(
                &work.context.dictionary[u32::try_from(actual[0][0]).unwrap().into()],
            )
            .into();
            assert_eq!(spelling, b"ash");
            assert_eq!(prepared(), workers + 1);
            work.worker.ended();
        }
    }
}

#[test]
fn bad_pattern_faults_in_the_files_that_reach_the_node() {
    let recorder = Recorder::default();
    let mut work = matching_files("[", recorder.clone());
    let prepared = || {
        let snapshot = recorder.snapshot().unwrap();
        let points = &snapshot.threads[&std::thread::current().id()].points;
        (
            points["operators.prepare.select"].calls,
            points["operators.compare.bind.matches"].calls,
        )
    };
    assert_eq!(prepared(), (1, 1));
    work.worker.ended();
    assert_eq!(prepared(), (1, 1));
    for _file in 0_u8..2 {
        assert!(matches!(
            run_factory::execute(&mut work),
            Err(crate::operator_catalog::errors::OperatorFault::InvalidPattern(_))
        ));
        assert_eq!(prepared(), (1, 1), "the shared refused literal was rebound");
        work.worker.ended();
    }
}

#[test]
fn binds_once_per_worker_at_first_ask() {
    let mut work = matching_files("ash$", Recorder::default());
    let shared = Arc::clone(work.plan.as_ref().nodes[0].binding.as_ref().unwrap());
    assert!(work.worker.frame().scratch.steps.is_empty());
    drop(run_factory::execute(&mut work).unwrap());
    let local = Arc::clone(work.worker.frame().scratch.steps[0].as_ref().unwrap());
    assert!(!Arc::ptr_eq(&shared, &local));
    work.worker.ended();
    drop(run_factory::execute(&mut work).unwrap());
    assert!(Arc::ptr_eq(
        &local,
        work.worker.frame().scratch.steps[0].as_ref().unwrap()
    ));
    *work.worker.frame_mut() = FileBuffers::from(Store::<false>::default());
    drop(run_factory::execute(&mut work).unwrap());
    assert!(!Arc::ptr_eq(
        &local,
        work.worker.frame().scratch.steps[0].as_ref().unwrap()
    ));
}

#[test]
fn keyed_and_whole_reads_share_one_matcher_per_worker() {
    let fixture_words = crate::kernel_fixture::symbols(Off);
    let recorded = Recorder::default();
    let mut words = fixture_words.layer(&FrozenDictionary::default());
    let [ash, pine, oak] = [b"ash".as_slice(), b"pine".as_slice(), b"oak".as_slice()]
        .map(|text| u64::from(u32::from(fixture_words.intern(&mut words, text.into()))));
    let shape = Shape::from(vec![ShapeColumn {
        name: "text".to_owned().into(),
        kind: CellKind::Symbol,
    }]);
    let left = TestTable::from_rows(&shape, &[&[ash], &[pine]]);
    let right = TestTable::from_rows(&shape, &[&[ash], &[pine], &[oak], &[oak]]);
    let selected = OperatorCall::Select(matching_select("^a"));
    let anti = OperatorCall::Antijoin(AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: vec!["text".to_owned().into()],
        right_on: vec!["text".to_owned().into()],
    });
    let mut work = run_factory::using_dictionary(
        run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[
            (&selected, &[PlanInput::Relation(1.into())]),
            (
                &anti,
                &[PlanInput::Relation(0.into()), PlanInput::Node(0.into())],
            ),
        ],
        &[shape.clone(), shape],
        vec![left, right],
        recorded.clone(),
        words,
    )
    .unwrap();
    let count = || {
        recorded.snapshot().unwrap().threads[&std::thread::current().id()].points["operators.prepare.select"].calls
    };
    assert_eq!(count(), 1);
    for expected in 2..=3 {
        *work.worker.frame_mut() = FileBuffers::from(Store::<false>::default());
        let NodeTable::Materialized(keyed) = run_factory::execute(&mut work).unwrap() else {
            panic!("keyed anti result")
        };
        assert_eq!(keyed.rows_as_words(), [vec![pine]]);
        assert!(matches!(work.worker.rows(0.into()), NodeRows::Absent));
        assert_eq!(count(), expected);
        work.worker.ended();
        work.worker.protect(&[0.into()]);
        let NodeTable::Materialized(whole) = run_factory::execute(&mut work).unwrap() else {
            panic!("materialized anti result")
        };
        assert_eq!(whole.rows_as_words(), keyed.rows_as_words());
        assert_eq!(count(), expected);
    }
}

const ORIGINAL: &str =
    "crates/ryo/crates/operators/src/inbound/use_cases/run/use_case_test/shared_index/test.rs";
#[test]
fn three_probes_share_their_right_table() {
    let program = test_probes::join_steps(PlanInput::Relation(3.into()));
    let mut sharing = test_probes::indexed_worker(&program, FILES[0], true);
    let mut independent = test_probes::indexed_worker(&program, FILES[0], false);
    let mut other = test_probes::indexed_worker(&program, FILES[0], false);
    let shape = PreparedNode::from((&sharing.plan, 0.into())).shape.clone();
    for (file, names) in FILES.into_iter().enumerate() {
        if file != 0 {
            for (worker, shared) in [
                (&mut sharing, true),
                (&mut independent, false),
                (&mut other, false),
            ] {
                worker.worker.ended();
                worker.input.tables = test_probes::indexed_inputs(names, &shape, shared);
            }
        }
        test_probes::plant_foreign_postings(&other, &shape);
        assert_eq!(test_probes::populated(&sharing), 0);
        assert!(matches!(sharing.worker.rows(4.into()), NodeRows::Absent));
        let mut all_equal = true;
        let mut last_mismatch = false;
        for ordinal in 2..5_u32 {
            let expected = test_probes::original_pairs(names, ordinal);
            let actual = test_streams::output(&mut sharing, ordinal).unwrap();
            let private = test_streams::output(&mut independent, ordinal).unwrap();
            assert_eq!(actual, expected);
            all_equal &= actual == private;
            let misbound = test_streams::output(&mut other, ordinal).unwrap();
            if ordinal == 4 {
                last_mismatch = misbound != actual;
            } else {
                assert_eq!(misbound, actual);
            }
            if ordinal == 2 {
                assert!(matches!(sharing.worker.table(4.into()), NodeTable::Absent));
                sharing.worker.protect(&[4.into()]);
                let NodeTable::Materialized(prior) = sharing.worker.table(2.into()) else {
                    panic!("missing first probe")
                };
                sharing.worker.frame_mut().store.release(prior);
                assert_eq!(test_probes::populated(&sharing), 1);
            }
        }
        assert!(all_equal);
        assert!(last_mismatch);
        if file == 0 {
            crate::cases::check(
                ORIGINAL,
                "an_engine_use_of_a_last_probe_not_yet_made_keeps_its_shared_index",
                &1,
                &test_probes::populated(&sharing),
            );
            crate::cases::check(
                ORIGINAL,
                "probes_of_one_right_side_read_it_once",
                &1,
                &test_probes::populated(&sharing),
            );
            crate::cases::check(
                ORIGINAL,
                "probes_with_their_own_indexes_fail_probes_of_one_right_side_read_it_once",
                &3,
                &test_probes::populated(&independent),
            );
        } else {
            crate::cases::check(
                ORIGINAL,
                "a_shared_index_answers_what_its_own_index_answers",
                &true,
                &all_equal,
            );
            crate::cases::check(
                ORIGINAL,
                "an_index_shared_across_right_rows_fails_a_shared_index_answers_what_its_own_index_answers",
                &true,
                &last_mismatch,
            );
        }
    }
}
