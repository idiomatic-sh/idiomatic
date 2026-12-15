//! Matcher preparation and reuse across worker and file boundaries.
#![cfg(test)]
use crate::run::service::{ended, protect, rows};
use crate::run::service_test::all_selected;
use crate::test_tables::{self as tables, TestTable};
use crate::test_worker as builder;
use crate::{NodeRows, NodeTable, OperatorCall, PlanInput};
use ryo_table::table::{
    schema::Shape,
    types::{CellKind, ShapeColumn},
};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;

/// A projected text and a worker-local, prepared regex predicate.
fn matching_select(pattern: &str) -> crate::SelectArguments {
    use crate::{
        ExpressionColumn, Function, FunctionCall, PlanConstant, PlanExpression, RowCondition,
    };
    let OperatorCall::Select(mut select) = all_selected() else {
        panic!("fixture requires the registered Select")
    };
    select.condition = RowCondition::Tested(
        PlanExpression::Call(FunctionCall {
            function: Function::Matches,
            arguments: vec![
                PlanExpression::Column(ExpressionColumn {
                    alias: crate::SourceAlias::Unwritten,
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
    observer: instrumentation::recording::Recorder,
) -> builder::Work<
    instrumentation::recording::Recorder,
    impl ryo_tree::tree_read::interface::TreeReadServicePort + use<>,
    impl ryo_symbols::intern::interface::InternServicePort + use<>,
    impl ryo_operators::prefix::interface::PrefixServicePort + use<>,
> {
    use ryo_symbols::intern::interface::InternServicePort as _;

    let fixture_words = ryo_symbols::factory::new(instrumentation::Off);
    let select = matching_select(pattern);
    let mut dictionary =
        fixture_words.layer(&ryo_symbols::lookup::types::FrozenDictionary::default());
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
    builder::using_dictionary(
        builder::empty_tree(),
        ryo_symbols::factory::new(instrumentation::Off),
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
    let recorder = instrumentation::recording::Recorder::default();
    let mut work = matching_files("^a", recorder.clone());
    let prepared = || {
        recorder.snapshot().unwrap().threads[&std::thread::current().id()].points["operators.prepare.select"].calls
    };
    assert_eq!(prepared(), 1);
    for workers in 1..=6 {
        work.worker = crate::FileBuffers::from(tables::Store::<false>::default());
        for _file in 0_i32..2_i32 {
            let NodeTable::Materialized(matched) = builder::execute(&mut work).unwrap() else {
                panic!("expected one matched spelling")
            };
            let actual = matched.rows_as_words();
            assert_eq!(actual.len(), 1);
            let spelling: &[u8] = ryo_symbols::lookup::types::TextBytes::from(
                &work.context.dictionary[u32::try_from(actual[0][0]).unwrap().into()],
            )
            .into();
            assert_eq!(spelling, b"ash");
            assert_eq!(prepared(), workers + 1);
            ended(&mut work.worker);
        }
    }
}

#[test]
fn bad_pattern_faults_in_the_files_that_reach_the_node() {
    let recorder = instrumentation::recording::Recorder::default();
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
    ended(&mut work.worker);
    assert_eq!(prepared(), (1, 1));
    for _file in 0_u8..2 {
        assert!(matches!(
            builder::execute(&mut work),
            Err(crate::OperatorFault::InvalidPattern(_))
        ));
        assert_eq!(prepared(), (1, 1), "the shared refused literal was rebound");
        ended(&mut work.worker);
    }
}

#[test]
fn binds_once_per_worker_at_first_ask() {
    use std::sync::Arc;
    let mut work = matching_files("ash$", instrumentation::recording::Recorder::default());
    let shared = Arc::clone(work.plan.as_ref().nodes[0].binding.as_ref().unwrap());
    assert!(work.worker.scratch.steps.is_empty());
    drop(builder::execute(&mut work).unwrap());
    let local = Arc::clone(work.worker.scratch.steps[0].as_ref().unwrap());
    assert!(!Arc::ptr_eq(&shared, &local));
    ended(&mut work.worker);
    drop(builder::execute(&mut work).unwrap());
    assert!(Arc::ptr_eq(
        &local,
        work.worker.scratch.steps[0].as_ref().unwrap()
    ));
    work.worker = crate::FileBuffers::from(tables::Store::<false>::default());
    drop(builder::execute(&mut work).unwrap());
    assert!(!Arc::ptr_eq(
        &local,
        work.worker.scratch.steps[0].as_ref().unwrap()
    ));
}

#[test]
fn keyed_and_whole_reads_share_one_matcher_per_worker() {
    use ryo_symbols::intern::interface::InternServicePort as _;

    let fixture_words = ryo_symbols::factory::new(instrumentation::Off);
    let recorded = instrumentation::recording::Recorder::default();
    let mut words = fixture_words.layer(&ryo_symbols::lookup::types::FrozenDictionary::default());
    let [ash, pine, oak] = [b"ash".as_slice(), b"pine".as_slice(), b"oak".as_slice()]
        .map(|text| u64::from(u32::from(fixture_words.intern(&mut words, text.into()))));
    let shape = Shape::from(vec![ShapeColumn {
        name: "text".to_owned().into(),
        kind: CellKind::Symbol,
    }]);
    let left = TestTable::from_rows(&shape, &[&[ash], &[pine]]);
    let right = TestTable::from_rows(&shape, &[&[ash], &[pine], &[oak], &[oak]]);
    let selected = OperatorCall::Select(matching_select("^a"));
    let anti = OperatorCall::Antijoin(crate::AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: vec!["text".to_owned().into()],
        right_on: vec!["text".to_owned().into()],
    });
    let mut work = builder::using_dictionary(
        builder::empty_tree(),
        ryo_symbols::factory::new(instrumentation::Off),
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
        work.worker = crate::FileBuffers::from(tables::Store::<false>::default());
        let NodeTable::Materialized(keyed) = builder::execute(&mut work).unwrap() else {
            panic!("keyed anti result")
        };
        assert_eq!(keyed.rows_as_words(), [vec![pine]]);
        assert!(matches!(rows(&work.worker, 0.into()), NodeRows::Absent));
        assert_eq!(count(), expected);
        ended(&mut work.worker);
        protect(&mut work.worker, &[0.into()]);
        let NodeTable::Materialized(whole) = builder::execute(&mut work).unwrap() else {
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
    use crate::run::service::{ended, rows};
    use crate::test_probes::{FILES, indexed_inputs, indexed_worker, join_steps, populated};
    use crate::test_streams::output;
    use crate::{NodeRows, PlanInput};
    let program = join_steps(PlanInput::Relation(3.into()));
    let mut sharing = indexed_worker(&program, FILES[0], true);
    let mut independent = indexed_worker(&program, FILES[0], false);
    let mut other = indexed_worker(&program, FILES[0], false);
    let shape = crate::prepare::service::shape(&sharing.plan, 0.into()).clone();
    for (file, names) in FILES.into_iter().enumerate() {
        if file != 0 {
            for (worker, shared) in [
                (&mut sharing, true),
                (&mut independent, false),
                (&mut other, false),
            ] {
                ended(&mut worker.worker);
                worker.input.tables = indexed_inputs(names, &shape, shared);
            }
        }
        crate::test_probes::plant_foreign_postings(&other, &shape);
        assert_eq!(populated(&sharing), 0);
        assert!(matches!(rows(&sharing.worker, 4.into()), NodeRows::Absent));
        let mut all_equal = true;
        let mut last_mismatch = false;
        for ordinal in 2..5_u32 {
            let expected = crate::test_probes::original_pairs(names, ordinal);
            let actual = output(&mut sharing, ordinal).unwrap();
            let private = output(&mut independent, ordinal).unwrap();
            assert_eq!(actual, expected);
            all_equal &= actual == private;
            let misbound = output(&mut other, ordinal).unwrap();
            if ordinal == 4 {
                last_mismatch = misbound != actual;
            } else {
                assert_eq!(misbound, actual);
            }
            if ordinal == 2 {
                assert!(matches!(
                    crate::run::service::table(&sharing.worker, 4.into()),
                    NodeTable::Absent
                ));
                protect(&mut sharing.worker, &[4.into()]);
                let NodeTable::Materialized(prior) =
                    crate::run::service::table(&sharing.worker, 2.into())
                else {
                    panic!("missing first probe")
                };
                sharing.worker.store.release(prior);
                assert_eq!(populated(&sharing), 1);
            }
        }
        assert!(all_equal);
        assert!(last_mismatch);
        if file == 0 {
            crate::cases::check(
                ORIGINAL,
                "an_engine_use_of_a_last_probe_not_yet_made_keeps_its_shared_index",
                &1,
                &populated(&sharing),
            );
            crate::cases::check(
                ORIGINAL,
                "probes_of_one_right_side_read_it_once",
                &1,
                &populated(&sharing),
            );
            crate::cases::check(
                ORIGINAL,
                "probes_with_their_own_indexes_fail_probes_of_one_right_side_read_it_once",
                &3,
                &populated(&independent),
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
