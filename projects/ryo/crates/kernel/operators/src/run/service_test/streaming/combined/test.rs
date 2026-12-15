//! The original 10,000/40,000 experiment counts actual stages over identical input mixtures.
#![cfg(test)]
const SOURCE: &str = "crates/ryo/crates/operators/src/inbound/use_cases/run/use_case_test/streaming/combined/test.rs";
#[test]
fn stage_visits() {
    let small = crate::test_streams::three_stages(10_000);
    let large = crate::test_streams::three_stages(40_000);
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
    use crate::PlanInput;
    use crate::run::service::{ended, protect};
    use crate::test_feeds::{ordered, prepared, text_program};
    use crate::test_streams::output;
    let edge = PlanInput::Relation(2.into());
    let mut pair = ordered(0, false, edge);
    pair.extend(ordered(4, true, edge));
    let mut compared = 0_usize;
    for (steps, is_text) in [(text_program(), true), (pair, false)] {
        let holds = (0..u32::try_from(steps.len()).unwrap())
            .map(Into::into)
            .collect::<Vec<_>>();
        let names = ["alpha", "beta", "other", "alpha", "gamma", "beta"];
        let mut normal = prepared(
            &steps,
            &names,
            instrumentation::recording::Recorder::default(),
        );
        let mut held = prepared(
            &steps,
            &names,
            instrumentation::recording::Recorder::default(),
        );
        for (i, _) in steps.iter().enumerate() {
            ended(&mut normal.worker);
            ended(&mut held.worker);
            protect(&mut held.worker, &holds);
            let n = u32::try_from(i).unwrap();
            let real = output(&mut normal, n);
            assert_eq!(real, output(&mut held, n), "original node {n}");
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
                        .map(|row| (crate::test_streams::text(&mut normal, row[0]), row[1]))
                        .collect::<std::collections::BTreeMap<_, _>>();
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
    use crate::PlanInput;
    use crate::test_feeds::{ordered, prepared};
    use crate::test_streams::{node, output};
    let mut steps = vec![(
        crate::run::service_test::all_selected(),
        vec![PlanInput::Relation(2.into())],
    )];
    steps.extend(ordered(1, false, node(0)));
    let mut w = prepared(
        &steps,
        &["alpha", "beta", "other", "alpha", "gamma", "beta"],
        instrumentation::recording::Recorder::default(),
    );
    let kept = output(&mut w, 4).unwrap();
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
    use crate::test_streams::{extend, file, join, node, number, output};
    use crate::{
        ExpressionColumn, ExpressionPair, FactRows, Function, FunctionCall, NodeRows, OperatorCall,
        PlanExpression, PlanInput, PlanInputs as _, RowCondition, SourceAlias,
        run::service::{ended, rows},
    };
    let names = (0..10_usize).map(|i| format!("n{i}")).collect::<Vec<_>>();
    let names = names.iter().map(String::as_str).collect::<Vec<_>>();
    let hosted = PlanInput::Hosted(0.into());
    let OperatorCall::Select(mut rhs_join) = join(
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
            crate::test_streams::literal("1"),
        ],
    });
    rhs_join.condition = RowCondition::Tested(
        PlanExpression::And(ExpressionPair {
            left: Box::new(crate::compare::service::expression(&pair).clone()),
            right: Box::new(suffix),
        })
        .into(),
    );
    let calls = [
        (crate::run::service_test::all_selected(), vec![hosted]),
        (OperatorCall::Select(rhs_join), vec![node(0), hosted]),
        (extend(vec![("one", number(1))]), vec![node(1)]),
    ];
    let mut w = file(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(instrumentation::Off),
        &calls,
        &names,
        (0..100_000).map(|i| (names[i % 10], 1)),
        instrumentation::Off,
    )
    .unwrap();
    let mut next = file(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(instrumentation::Off),
        &calls,
        &names,
        (0..3).map(|i| (names[i], 1)),
        instrumentation::Off,
    )
    .unwrap();
    let FactRows::Lent(original_large) = w.input.facts(0.into()) else {
        panic!("missing original large file")
    };
    let FactRows::Lent(small) = next.input.facts(0.into()) else {
        panic!("missing next file")
    };
    w.input.hosted.push(original_large);
    let large = output(&mut w, 2).unwrap();
    assert_eq!(large.len(), 10_000);
    for (idx, row) in large.iter().enumerate() {
        let original = 10 * u64::try_from(idx).unwrap() + 1;
        assert_eq!(row.as_slice(), [original, original, 1]);
    }
    ended(&mut w.worker);
    for n in 0..3 {
        assert!(matches!(rows(&w.worker, n.into()), NodeRows::Absent));
    }
    w.input.hosted[0] = small.clone();
    next.input.hosted.push(small);
    assert_eq!(output(&mut next, 2).unwrap(), [vec![1, 1, 1]]);
    crate::cases::check(
        SOURCE,
        "chain_scratch_stays_bounded_after_a_large_file",
        &vec![vec![1, 1, 1]],
        &output(&mut w, 2).unwrap(),
    );
}
