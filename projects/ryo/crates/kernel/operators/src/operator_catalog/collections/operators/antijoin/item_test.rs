//! Observe the operation through its real file-worker and store ports.

#[test]
fn physical_probe() -> Result<(), crate::OperatorFault> {
    let source = "crates/ryo/crates/operators/src/domain/physical_plan/collections/kernels/probe/item_test.rs";
    let anti = crate::OperatorCall::Antijoin(crate::AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: vec!["0".to_owned().into()],
        right_on: vec!["0".to_owned().into()],
    });
    let shape = crate::test_dispatch::numeric_shape(1);
    let point = "operators.kernel.antijoin.probe";

    crate::cases::check(
        source,
        "an_antijoin_runs_it",
        &true,
        &(crate::test_dispatch::entered_kernel(
            &anti,
            &[(&shape, &[&[3], &[7]]), (&shape, &[&[7]])],
            &[&[3]],
            point,
        )?),
    );
    crate::cases::check(
        source,
        "a_union_does_not_run_it",
        &false,
        &(crate::test_dispatch::union_entered(point)?),
    );
    Ok(())
}

#[test]
fn physical_probe_right() -> Result<(), crate::OperatorFault> {
    let source = "crates/ryo/crates/operators/src/domain/physical_plan/collections/kernels/probe_right/item_test.rs";
    let anti = crate::OperatorCall::Antijoin(crate::AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: vec!["0".to_owned().into()],
        right_on: vec!["0".to_owned().into()],
    });
    let shape = crate::test_dispatch::numeric_shape(1);
    let union = crate::OperatorCall::Union(crate::UnionArguments {
        left: 0.into(),
        right: 1.into(),
        extra: Vec::new(),
    });
    for (label, call, expected, expected_index) in [
        ("an_antijoin_runs_it", anti, vec![vec![3]], true),
        (
            "a_union_does_not_run_it",
            union,
            vec![vec![3], vec![7]],
            false,
        ),
    ] {
        let left = crate::test_tables::TestTable::from_rows(&shape, &[&[3], &[7]]);
        let right = crate::test_tables::TestTable::from_rows(&shape, &[&[7]]);
        let mut work = crate::test_worker::restore(
            &call,
            [
                crate::PlanInput::Relation(0.into()),
                crate::PlanInput::Relation(1.into()),
            ],
            &[shape.clone(), shape.clone()],
            vec![left.clone(), right.clone()],
            instrumentation::Off,
        )?;
        assert_eq!(crate::test_streams::output(&mut work, 0)?, expected);
        let cached = |table: &crate::test_tables::TestTable| {
            table
                .reader()
                .postings()
                .iter()
                .any(|slot| slot.get().is_some())
        };
        crate::cases::check(
            source,
            label,
            &(false, expected_index),
            &(cached(&left), cached(&right)),
        );
    }
    Ok(())
}
