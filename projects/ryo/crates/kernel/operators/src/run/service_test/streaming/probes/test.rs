//! Keyed probes and demand-driven producer evaluation.
#![cfg(test)]
use crate::compare::types::Function;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::AntijoinArguments;
use crate::operator_catalog::types::OperatorCall;
use crate::operator_catalog::types::UnionArguments;
use crate::plan_inputs::interface::PlanInputsServicePort as _;
use crate::prepare::types::PlanInput;
use crate::run::interface::RunServicePort;
use crate::run::service_test;
use crate::run::types::FactRows;
use crate::run::types::NodeRows;
use crate::run::types::NodeTable;
use crate::test_probes;
use crate::test_probes::{anti, filter};
use crate::test_streams;
use crate::test_streams::{node, number, relation};
use crate::test_tables::Store;
use crate::test_tables::TestTable;
use crate::test_worker as run_factory;
use crate::test_worker::Work;
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use std::sync::atomic::Ordering;

pub(in crate::run::service_test::streaming) fn anti_fixture(
    right: &OperatorCall,
    right_inputs: &[PlanInput<'_>],
    left_rows: &[&[u64]],
) -> Work<
    impl TreeReadServicePort + use<>,
    impl InternServicePort + use<>,
    impl RunServicePort<Store> + use<>,
> {
    let schema = Shape::from(vec![
        ShapeColumn {
            name: String::from("key").into(),
            kind: CellKind::Number,
        },
        ShapeColumn {
            name: String::from("payload").into(),
            kind: CellKind::Number,
        },
    ]);
    let left = TestTable::from_rows(&schema, left_rows);
    let rhs = TestTable::from_rows(
        &schema,
        &[
            &[4, 20],
            &[4, 22],
            &[8, 80],
            &[9, 90],
            &[10, 100],
            &[20, 200],
        ],
    );
    let other = TestTable::from_rows(&schema, &[&[9, 999], &[9, 90], &[40, 20]]);
    let names = || vec![String::from("key").into(), String::from("payload").into()];
    let outer = OperatorCall::Antijoin(AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: names(),
        right_on: names(),
    });
    run_factory::restore_graph(
        run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[
            (right, right_inputs),
            (
                &outer,
                &[PlanInput::Relation(0.into()), PlanInput::Node(0.into())],
            ),
        ],
        &[schema.clone(), schema.clone(), schema],
        vec![left, rhs, other],
        Off,
    )
    .unwrap()
}

#[test]
fn keyed_antijoin_does_not_make_its_right_whole() {
    for (left_rows, expected, unique_keys) in [
        (
            vec![&[9, 91][..], &[4, 20], &[4, 22], &[4, 21]],
            vec![vec![9, 91], vec![4, 21]],
            vec![4, 9],
        ),
        (
            vec![&[9, 91][..], &[8, 80], &[4, 21]],
            vec![vec![9, 91], vec![4, 21]],
            vec![4, 8, 9],
        ),
    ] {
        let mut work = anti_fixture(
            &service_test::all_selected(),
            &[PlanInput::Relation(1.into())],
            &left_rows,
        );
        let FactRows::Lent(lhs) = work.input.facts(0.into()) else {
            panic!("left facts");
        };
        let yielded = work
            .worker
            .as_ref()
            .each_key(&lhs, 0.into())
            .map(u64::from)
            .collect::<Vec<_>>();
        assert_eq!(yielded, unique_keys);
        let before = work.worker.as_ref().key_reads().load(Ordering::Relaxed);
        let NodeTable::Materialized(actual) = run_factory::execute(&mut work).unwrap() else {
            panic!("missing anti output");
        };
        assert_eq!(actual.rows_as_words(), expected);
        assert!(matches!(work.worker.rows(0.into()), NodeRows::Absent));
        assert_eq!(
            work.worker.as_ref().key_reads().load(Ordering::Relaxed) - before,
            1
        );
        assert_eq!(u64::from(work.worker.counts().step_runs), 2);
    }
}

#[test]
fn keyed_read_matches_whole() {
    let names = || vec![String::from("key").into(), String::from("payload").into()];
    let left = [&[9, 91][..], &[4, 20], &[4, 21], &[9, 90]];
    for (right, inputs) in [
        (
            service_test::all_selected(),
            vec![PlanInput::Relation(1.into())],
        ),
        (
            OperatorCall::Union(UnionArguments {
                left: 0.into(),
                right: 1.into(),
                extra: Vec::new(),
            }),
            vec![PlanInput::Relation(1.into()), PlanInput::Relation(2.into())],
        ),
        (
            OperatorCall::Antijoin(AntijoinArguments {
                left: 0.into(),
                right: 1.into(),
                left_on: names(),
                right_on: names(),
            }),
            vec![PlanInput::Relation(1.into()), PlanInput::Relation(2.into())],
        ),
    ] {
        let mut work = anti_fixture(&right, &inputs, &left);
        let NodeTable::Materialized(keyed) = run_factory::execute(&mut work).unwrap() else {
            panic!("no keyed output");
        };
        assert!(matches!(work.worker.rows(0.into()), NodeRows::Absent));
        work.worker.ended();
        work.worker.protect(&[0.into()]);
        let NodeTable::Materialized(whole) = run_factory::execute(&mut work).unwrap() else {
            panic!("no whole output");
        };
        assert!(matches!(
            work.worker.rows(0.into()),
            NodeRows::Materialized(_)
        ));
        assert_eq!(keyed.rows_as_words(), whole.rows_as_words());
    }
}

#[test]
fn producer_not_read_is_absent() {
    let mut work = anti_fixture(
        &service_test::all_selected(),
        &[PlanInput::Relation(1.into())],
        &[],
    );
    assert!(matches!(
        run_factory::execute(&mut work).unwrap(),
        NodeTable::Empty
    ));
    assert!(matches!(work.worker.rows(0.into()), NodeRows::Absent));
    assert!(!work.worker.frame().scratch.fills.0.contains(&1.into()));
}

const SOURCE: &str =
    "crates/ryo/crates/operators/src/inbound/use_cases/run/use_case_test/streaming/probes/test.rs";
#[test]
fn paired_rows() {
    const WIDTH: usize = 7_020;
    let left = test_probes::left_columns();
    let regular = || vec![(service_test::all_selected(), vec![relation()])];
    let scenario = |mut calls: Vec<_>, call, inputs| {
        calls.push((call, inputs));
        calls
    };
    let all = test_probes::candidate_rows(WIDTH);
    let matched = |n: usize, only_suffix: bool| {
        (0..u64::try_from(n).unwrap())
            .filter(|i| !only_suffix || (i / 2) % 10 == 1)
            .flat_map(|i| [vec![i, (i / 2) * 2], vec![i, (i / 2) * 2 + 1]])
            .collect::<Vec<_>>()
    };
    let pair_inputs = || vec![node(0), relation()];
    let right = scenario(regular(), test_probes::filtered_pair(), pair_inputs());
    let twice = vec![
        (service_test::all_selected(), vec![relation()]),
        (test_streams::join("name", "name", &left), pair_inputs()),
        (
            OperatorCall::Intersection(test_probes::set()),
            vec![node(1), relation()],
        ),
    ];
    for (label, calls, size, expected) in [
        (
            "a_probe_left_pipeline_streams_into_it",
            scenario(regular(), test_probes::both(), pair_inputs()),
            WIDTH,
            matched(WIDTH, false),
        ),
        (
            "a_probe_left_pipeline_streams_into_a_semi_probe_dropping_repeats",
            scenario(
                regular(),
                OperatorCall::Intersection(test_probes::set()),
                pair_inputs(),
            ),
            WIDTH,
            all.clone(),
        ),
        (
            "a_probe_left_pipeline_streams_into_an_anti_probe_of_an_empty_right",
            vec![
                (test_streams::equals("name", "absent"), vec![relation()]),
                (service_test::all_selected(), vec![relation()]),
                (anti(), vec![node(1), node(0)]),
            ],
            WIDTH,
            all.clone(),
        ),
        (
            "a_probe_keeps_its_filtered_right_rows_across_every_chunk",
            right,
            WIDTH,
            matched(WIDTH, true),
        ),
        (
            "two_probes_of_one_chain_each_read_their_own_index",
            twice,
            4_680,
            all[..4_680].to_vec(),
        ),
        (
            "an_inner_probe_of_a_held_nodes_table_answers_as_the_held_twin",
            vec![
                (filter(Function::StartsWith, "n"), vec![relation()]),
                (service_test::all_selected(), vec![relation()]),
                (test_probes::both(), vec![node(1), node(0)]),
            ],
            WIDTH,
            matched(WIDTH, false),
        ),
        (
            "an_anti_probe_of_a_held_nodes_table_answers_as_the_held_twin",
            vec![
                (filter(Function::EndsWith, "1"), vec![relation()]),
                (service_test::all_selected(), vec![relation()]),
                (anti(), vec![node(1), node(0)]),
            ],
            WIDTH,
            all.iter().filter(|row| row[3] % 10 != 1).cloned().collect(),
        ),
    ] {
        let last = u32::try_from(calls.len() - 1).unwrap();
        let whole = test_probes::paired(&calls, size);
        let mut kept = test_probes::paired(&calls, size);
        kept.worker
            .protect(&(0..last).map(Into::into).collect::<Vec<_>>());
        let mut unprotected = whole;
        let value = test_streams::output(&mut unprotected, last).unwrap();
        assert_eq!(test_streams::output(&mut kept, last).unwrap(), value);
        crate::cases::check(SOURCE, label, &expected, &value);
    }
}
#[test]
fn one_large_match() {
    let calls = [
        (test_streams::equals("name", "y"), vec![relation()]),
        (
            test_streams::join(
                "file",
                "file",
                &[("left", "l", "node"), ("right", "r", "node")],
            ),
            vec![node(0), relation()],
        ),
        (
            test_streams::extend(vec![("one", number(1))]),
            vec![node(1)],
        ),
    ];
    let mut worker = test_streams::file(
        run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &calls,
        &["x", "y"],
        std::iter::repeat_n(("x", 1), 20_000).chain([("y", 1)]),
        Off,
    )
    .unwrap();
    let actual = test_streams::output(&mut worker, 2).unwrap();
    let expected = (0..20_001_u64)
        .map(|id| vec![20_000, id, 1])
        .collect::<Vec<_>>();
    crate::cases::check(
        SOURCE,
        "one_left_row_past_the_bound_is_handed_on_whole",
        &expected,
        &actual,
    );
}
#[test]
fn physical_tree_probe() {
    let mut work = test_probes::wide_tree();
    let children = test_streams::output(&mut work, 2).unwrap();
    let expect = test_probes::tree_edges();
    assert_eq!(children, expect);
    let rows = test_streams::output(&mut work, 1).unwrap();
    let pairs = expect
        .into_iter()
        .map(|mut row| {
            let _child = row.pop();
            row
        })
        .collect::<Vec<_>>();
    crate::cases::check(
        SOURCE,
        "an_inner_probe_walking_the_tree_answers_as_the_held_twin",
        &pairs,
        &rows,
    );
}
#[test]
fn ordered_refusals() {
    let columns: &[&str] = &["n0", "n1", "n2", "n3", "["];
    for (label, bad, prior, span_fault) in [
        (
            "a_probe_right_fault_is_raised_before_any_left_row",
            0_usize,
            false,
            true,
        ),
        (
            "a_probe_of_a_faulting_right_is_fed_its_left_and_its_right_rows",
            4,
            false,
            false,
        ),
        (
            "a_probe_of_a_faulting_right_is_fed_its_own_rows_after_another_probe",
            4,
            true,
            false,
        ),
    ] {
        let left = if span_fault {
            test_streams::between()
        } else {
            service_test::all_selected()
        };
        let mut calls = vec![
            (test_probes::self_pattern(), vec![relation()]),
            (left, vec![relation()]),
            (test_probes::both(), vec![node(1), node(0)]),
        ];
        if prior {
            calls.push((test_probes::both(), vec![node(1), relation()]));
        }
        let shape = |invalid: bool| {
            (0..8_usize).map(move |i| {
                (
                    if i == bad { "[" } else { columns[i / 2] },
                    if invalid && i == 3 {
                        (2_u64 << 32_u32) | 1
                    } else {
                        1
                    },
                )
            })
        };
        let mut work = test_streams::file(
            run_factory::empty_tree(),
            crate::kernel_fixture::symbols(Off),
            &calls,
            columns,
            shape(span_fault),
            Off,
        )
        .unwrap();
        if prior {
            let first = test_streams::output(&mut work, 3).unwrap();
            assert_eq!(first.len(), 14);
        }
        let refusal = test_streams::output(&mut work, 2).unwrap_err();
        assert!(matches!(work.worker.rows(0.into()), NodeRows::Absent));
        assert_eq!(
            matches!(work.worker.rows(1.into()), NodeRows::Materialized(_)),
            !span_fault
        );
        if span_fault {
            crate::cases::check(SOURCE, label, &OperatorFault::InvalidSpan, &refusal);
            let mut fixed = test_streams::file(
                run_factory::empty_tree(),
                crate::kernel_fixture::symbols(Off),
                &calls,
                columns,
                shape(false),
                Off,
            )
            .unwrap();
            assert_eq!(
                test_probes::bad_regex(test_streams::output(&mut fixed, 2).unwrap_err()),
                "["
            );
        } else {
            crate::cases::check(
                SOURCE,
                label,
                &"[".to_owned(),
                &test_probes::bad_regex(refusal),
            );
        }
        assert!(matches!(work.worker.rows(2.into()), NodeRows::Absent));
        let answer = test_streams::output(&mut work, 0).unwrap_err();
        assert_eq!(test_probes::bad_regex(answer), "[");
    }
}
