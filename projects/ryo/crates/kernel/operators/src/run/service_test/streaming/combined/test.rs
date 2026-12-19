//! The original 10,000/40,000 experiment counts actual stages over identical input mixtures.
#![cfg(test)]
use crate::compare::types::ExpressionColumn;
use crate::compare::types::ExpressionPair;
use crate::compare::types::Function;
use crate::compare::types::FunctionCall;
use crate::compare::types::PlanExpression;
use crate::compare::types::SourceAlias;
use crate::operands::types::RowCondition;
use crate::operator_catalog::types::OperatorCall;
use crate::plan_inputs::interface::PlanInputsServicePort as _;
use crate::prepare::types::PlanInput;
use crate::run::types::FactRows;
use crate::run::types::NodeRows;
use crate::test_feeds;
use crate::test_streams;
use crate::test_streams::number;
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use std::collections::BTreeMap;
const SOURCE: &str = "crates/ryo/crates/operators/src/inbound/use_cases/run/use_case_test/streaming/combined/test.rs";
#[test]
fn stage_visits() {
    let small = test_streams::three_stages(10_000);
    let large = test_streams::three_stages(40_000);
    assert_eq!(small.1, [vec![0, 7], vec![1, 7], vec![2, 7]]);
    assert_eq!(large.1, small.1);
    crate::cases::check(
        SOURCE,
        "chained_work_grows_linearly_with_rows",
        &(3, 3),
        &(small.0, large.0),
    );
}

#[test]
fn all_original_arms() {
    let edge = PlanInput::Relation(2.into());
    let mut pair = test_feeds::ordered(0, false, edge);
    pair.extend(test_feeds::ordered(4, true, edge));
    let mut compared = 0_usize;
    for (steps, is_text) in [(test_feeds::text_program(), true), (pair, false)] {
        let holds = (0..u32::try_from(steps.len()).unwrap())
            .map(Into::into)
            .collect::<Vec<_>>();
        let names = ["alpha", "beta", "other", "alpha", "gamma", "beta"];
        let mut normal = test_feeds::prepared(&steps, &names, Recorder::default());
        let mut held = test_feeds::prepared(&steps, &names, Recorder::default());
        for (i, _) in steps.iter().enumerate() {
            normal.worker.ended();
            held.worker.ended();
            held.worker.protect(&holds);
            let n = u32::try_from(i).unwrap();
            let real = test_streams::output(&mut normal, n);
            assert_eq!(
                real,
                test_streams::output(&mut held, n),
                "original node {n}"
            );
            if is_text && [16, 18, 21, 23].contains(&n) {
                assert!(real.is_err(), "expected refusal for text node {n}");
            } else {
                assert!(real.is_ok(), "unexpected refusal for node {n}: {real:?}");
            }
            match (is_text, n) {
                (true, 0) => {
                    let rows = real.unwrap();
                    assert_eq!(rows.iter().map(|row| row[0]).collect::<Vec<_>>(), [0, 3]);
                }
                (true, 11) => {
                    let counts = real
                        .unwrap()
                        .into_iter()
                        .map(|row| (test_streams::text(&mut normal, row[0]), row[1]))
                        .collect::<BTreeMap<_, _>>();
                    assert_eq!(
                        counts,
                        [
                            (b"alpha".to_vec(), 2),
                            (b"beta".to_vec(), 2),
                            (b"gamma".to_vec(), 1),
                            (b"other".to_vec(), 1)
                        ]
                        .into()
                    );
                }
                (false, 7) => {
                    let minima = real
                        .unwrap()
                        .into_iter()
                        .map(|row| (row[0], row[1], row[2]))
                        .collect::<Vec<_>>();
                    assert_eq!(minima, [(1, 2, 0), (6, 7, 5), (8, 9, 3), (8, 10, 3)]);
                }
                _ => {}
            }
            compared += 1;
        }
    }
    crate::cases::check(
        SOURCE,
        "streamed_and_held_answer_the_same_on_every_combined_case",
        &38,
        &compared,
    );
}
#[test]
fn ordered_existence() {
    let mut steps = vec![(
        crate::run::service_test::all_selected(),
        vec![PlanInput::Relation(2.into())],
    )];
    steps.extend(test_feeds::ordered(1, false, test_streams::node(0)));
    let mut w = test_feeds::prepared(
        &steps,
        &["alpha", "beta", "other", "alpha", "gamma", "beta"],
        Recorder::default(),
    );
    let kept = test_streams::output(&mut w, 4).unwrap();
    let actual = kept
        .iter()
        .map(|row| (row[0], row[1], row[2]))
        .collect::<Vec<_>>();
    crate::cases::check(
        SOURCE,
        "an_ordered_probes_left_is_its_right_source_and_held",
        &[(1, 3, 2), (1, 4, 2), (6, 7, 5), (8, 11, 4)].as_slice(),
        &actual.as_slice(),
    );
}

#[test]
fn large_file_then_small_file() {
    let names = (0..10_usize).map(|i| format!("n{i}")).collect::<Vec<_>>();
    let names = names.iter().map(String::as_str).collect::<Vec<_>>();
    let hosted = PlanInput::Hosted(0.into());
    let OperatorCall::Select(mut rhs_join) = test_streams::join(
        "node",
        "node",
        &[("left", "l", "node"), ("right", "r", "node")],
    ) else {
        panic!("expected the registered operator shape")
    };
    let RowCondition::Tested(pair) = rhs_join.condition else {
        panic!("expected the registered operator shape")
    };
    let suffix = PlanExpression::Call(FunctionCall {
        function: Function::EndsWith,
        arguments: vec![
            PlanExpression::Column(ExpressionColumn {
                column: "name".to_owned().into(),
                alias: SourceAlias::Written("r".to_owned().into()),
            }),
            test_streams::literal("1"),
        ],
    });
    rhs_join.condition = RowCondition::Tested(
        PlanExpression::And(ExpressionPair {
            left: Box::new(pair.as_ref().clone()),
            right: Box::new(suffix),
        })
        .into(),
    );
    let calls = [
        (crate::run::service_test::all_selected(), vec![hosted]),
        (
            OperatorCall::Select(rhs_join),
            vec![test_streams::node(0), hosted],
        ),
        (
            test_streams::extend(vec![("one", number(1))]),
            vec![test_streams::node(1)],
        ),
    ];
    let mut w = test_streams::file(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &calls,
        &names,
        (0..100_000).map(|i| (names[i % 10], 1)),
        Off,
    )
    .unwrap();
    let mut next = test_streams::file(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &calls,
        &names,
        (0..3).map(|i| (names[i], 1)),
        Off,
    )
    .unwrap();
    let FactRows::Lent(original_large) = w.input.facts(0.into()) else {
        panic!("missing original large file")
    };
    let FactRows::Lent(small) = next.input.facts(0.into()) else {
        panic!("missing next file")
    };
    w.input.hosted.push(original_large);
    let large = test_streams::output(&mut w, 2).unwrap();
    assert_eq!(large.len(), 10_000);
    for (idx, row) in large.iter().enumerate() {
        let original = 10 * u64::try_from(idx).unwrap() + 1;
        assert_eq!(row.as_slice(), [original, original, 1]);
    }
    w.worker.ended();
    for n in 0..3 {
        assert!(matches!(w.worker.rows(n.into()), NodeRows::Absent));
    }
    w.input.hosted[0] = small.clone();
    next.input.hosted.push(small);
    assert_eq!(test_streams::output(&mut next, 2).unwrap(), [vec![1, 1, 1]]);
    crate::cases::check(
        SOURCE,
        "chain_scratch_stays_bounded_after_a_large_file",
        &vec![vec![1, 1, 1]],
        &test_streams::output(&mut w, 2).unwrap(),
    );
}
