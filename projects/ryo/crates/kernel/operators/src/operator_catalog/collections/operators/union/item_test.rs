//! The original set-union consumes both inputs and retains first encounter order.

use super::types::{UnionColumns, UnionSource};
use crate::operator_catalog::collections::operators::interface::UnionKernelServicePort as _;
use crate::test_tables::{Store, TestTable};
use ryo_table::table::{
    schema::Shape,
    types::{CellKind, ShapeColumn},
};
#[test]
fn union_aligns_reordered_columns_and_keeps_the_first_row() {
    let shape = Shape::from(vec![
        ShapeColumn {
            name: "file".to_owned().into(),
            kind: CellKind::File,
        },
        ShapeColumn {
            name: "id".to_owned().into(),
            kind: CellKind::Number,
        },
    ]);
    let reversed = Shape::from(vec![
        ShapeColumn {
            name: "id".to_owned().into(),
            kind: CellKind::Number,
        },
        ShapeColumn {
            name: "file".to_owned().into(),
            kind: CellKind::File,
        },
    ]);
    let left = TestTable::from_rows(&shape, &[&[1, 3], &[0, 2]]);
    let right = TestTable::from_rows(&reversed, &[&[2, 0], &[2, 1], &[3, 1]]);
    let recorder = instrumentation::recording::Recorder::default();
    let result = crate::test_worker::kernels(
        ryo_symbols::factory::new(instrumentation::Off),
        recorder.clone(),
    )
    .union(
        &mut Store::<false>::default(),
        &shape,
        &[
            UnionSource {
                input: 0.into(),
                reader: left.reader(),
            },
            UnionSource {
                input: 1.into(),
                reader: right.reader(),
            },
        ],
        UnionColumns::Restricted(&[1.into(), 0.into()]),
        &mut Vec::new(),
    )
    .expect("union");
    assert!(result.names().eq(["file", "id"]));
    assert_eq!(result.rows_as_words(), [vec![1, 3], vec![0, 2], vec![1, 2]]);
    let snapshot = recorder.snapshot().unwrap();
    let measured = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(
        measured["ryo_operators::operator_catalog::collections::operators::union::item::union"]
            .calls,
        1
    );
}

#[test]
fn restricted_union_refuses_wrong_width_and_missing_source_columns() {
    let owner = crate::test_worker::kernels(
        ryo_symbols::factory::new(instrumentation::Off),
        instrumentation::Off,
    );
    let shape = crate::test_dispatch::numeric_shape(2);
    let left = TestTable::from_rows(&shape, &[&[1, 2]]);
    let right = TestTable::from_rows(&crate::test_dispatch::numeric_shape(3), &[&[3, 4, 5]]);
    let sources = [
        UnionSource {
            input: 0.into(),
            reader: left.reader(),
        },
        UnionSource {
            input: 1.into(),
            reader: right.reader(),
        },
    ];
    let order = [2.into(), 0.into(), 1.into()];
    let valid = owner
        .union(
            &mut Store::<false>::default(),
            &shape,
            &sources,
            UnionColumns::Restricted(&order[..2]),
            &mut Vec::new(),
        )
        .expect("the right reader may have an extra column");
    assert_eq!(valid.rows_as_words(), [vec![1, 2], vec![5, 3]]);
    let outside = [0.into(), 3.into()];
    for columns in [&order[..1], &order[..], &outside[..]] {
        let result = owner.union(
            &mut Store::<false>::default(),
            &shape,
            &sources,
            UnionColumns::Restricted(columns),
            &mut Vec::new(),
        );
        assert!(matches!(result, Err(crate::OperatorFault::ShapeMismatch)));
    }
}

#[test]
fn union_validates_every_source_before_gathering_rows() {
    let owner = crate::test_worker::kernels(
        ryo_symbols::factory::new(instrumentation::Off),
        instrumentation::Off,
    );
    let shape = crate::test_dispatch::numeric_shape(2);
    let input = TestTable::from_rows(&shape, &[&[1, 2]]);
    let sources = [0, 1, 2].map(|ordinal| UnionSource {
        input: ordinal.into(),
        reader: input.reader(),
    });
    let order = [1.into(), 0.into(), 0.into(), 2.into()];
    let mut numbers = vec![17_u32.into()];
    let mut store = Store::<false>::default();
    let invalid = owner.union(
        &mut store,
        &shape,
        &sources,
        UnionColumns::Authored {
            width: 2.into(),
            columns: &order,
        },
        &mut numbers,
    );
    assert!(matches!(invalid, Err(crate::OperatorFault::ShapeMismatch)));
    assert_eq!(numbers, [17_u32.into()]);
    for (inputs, expected) in [
        (&sources[..1], crate::OperatorFault::MissingInput),
        (&sources[..], crate::OperatorFault::ShapeMismatch),
        (&sources[1..], crate::OperatorFault::ShapeMismatch),
    ] {
        let outcome = owner.union(
            &mut store,
            &shape,
            inputs,
            UnionColumns::Restricted(&order[..2]),
            &mut numbers,
        );
        assert_eq!(outcome.err(), Some(expected));
        assert_eq!(numbers, [17_u32.into()]);
    }
}

#[test]
fn authored_union_keeps_the_mapping_for_each_surviving_input_when_an_earlier_one_is_empty() {
    let recorder = instrumentation::recording::Recorder::default();
    let owner = crate::test_worker::kernels(
        ryo_symbols::factory::new(instrumentation::Off),
        recorder.clone(),
    );
    let shape = crate::test_dispatch::numeric_shape(2);
    let first = TestTable::from_rows(&shape, &[&[1, 2], &[5, 7]]);
    let third = TestTable::from_rows(&shape, &[&[2, 1], &[3, 4]]);
    let sources = [
        UnionSource {
            input: 0.into(),
            reader: first.reader(),
        },
        UnionSource {
            input: 2.into(),
            reader: third.reader(),
        },
    ];
    let mut store = Store::<false>::default();
    let mut numbers = Vec::new();
    let mappings = [0.into(), 1.into(), 1.into(), 0.into()];
    let result = owner
        .union(
            &mut store,
            &shape,
            &sources,
            UnionColumns::Authored {
                width: 2.into(),
                columns: &mappings,
            },
            &mut numbers,
        )
        .expect("the second mapping belongs to the third source");
    assert_eq!(result.rows_as_words(), [vec![1, 2], vec![5, 7], vec![4, 3]]);
    let invalid = owner.union(
        &mut store,
        &shape,
        &sources,
        UnionColumns::Authored {
            width: 2.into(),
            columns: &mappings[..3],
        },
        &mut numbers,
    );
    assert!(matches!(invalid, Err(crate::OperatorFault::ShapeMismatch)));
    let snapshot = recorder.snapshot().unwrap();
    let measured = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(measured["ryo_operators::operator_catalog::collections::operators::union::item::union_many"].calls, 2);
}

#[test]
fn physical_distinct() -> Result<(), crate::OperatorFault> {
    let source = "crates/ryo/crates/operators/src/domain/physical_plan/collections/kernels/distinct/item_test.rs";

    crate::cases::check(
        source,
        "a_projection_dropping_repeats_runs_it",
        &true,
        &crate::test_dispatch::project_entered("operators.kernel.project")?,
    );
    crate::cases::check(
        source,
        "a_projection_keeping_repeats_does_not_run_it",
        &false,
        &crate::test_dispatch::entered_kernel(
            &crate::test_streams::all_selected(),
            &[(&crate::test_dispatch::numeric_shape(1), &[&[3], &[3], &[7]])],
            &[&[3], &[3], &[7]],
            "operators.kernel.project",
        )?,
    );
    Ok(())
}

/// Compare both written associations over the same four hosted tables.
#[test]
fn union_succeeds() -> Result<(), crate::OperatorFault> {
    use crate::{OperatorCall, PlanInput, UnionArguments};
    let shape = crate::test_dispatch::numeric_shape(1);
    let hosts = [[1, 2], [1, 2], [2, 3], [1, 3]].map(|values| {
        let first = [values[0]];
        let second = [values[1]];
        TestTable::from_rows(&shape, &[&first, &second])
    });
    let call = OperatorCall::Union(UnionArguments {
        left: 0.into(),
        right: 1.into(),
        extra: Vec::new(),
    });
    let hosted = |id: u32| PlanInput::Hosted(id.into());
    let node = |id: u32| PlanInput::Node(id.into());
    let run = |inputs: [[PlanInput<'_>; 2]; 3]| {
        let steps = inputs.each_ref().map(|pair| (&call, pair.as_slice()));
        let mut work = crate::test_worker::restore_graph(
            crate::builder::empty_tree(),
            ryo_symbols::factory::new(instrumentation::Off),
            &steps,
            &vec![shape.clone(); 4],
            Vec::new(),
            instrumentation::Off,
        )?;
        work.input.hosted = hosts.to_vec();
        crate::test_streams::output(&mut work, 2)
    };
    let balanced = run([
        [hosted(0), hosted(1)],
        [hosted(2), hosted(3)],
        [node(0), node(1)],
    ])?;
    let left_deep = run([
        [hosted(0), hosted(1)],
        [node(0), hosted(2)],
        [node(1), hosted(3)],
    ])?;
    let expected = vec![vec![1], vec![2], vec![3]];
    crate::cases::check(
        "crates/ryo/crates/execution/src/inbound/use_cases/execution/use_case_test/union/test.rs",
        "repeated_or_alternatives_are_one_finding_in_balanced_or_left_deep_order",
        &(&expected, &expected),
        &(&balanced, &left_deep),
    );
    Ok(())
}

/// Whole-row and key-only probes differ on the second value and on repeated left rows.
#[test]
fn domain_set_rows_service_test_succeeds() -> Result<(), crate::OperatorFault> {
    use crate::{
        AntijoinArguments, OperatorCall, SetArguments, StepInputs, UnionArguments,
        test_dispatch::hosted_rowset,
    };
    let source = "crates/ryo/crates/operators/src/domain/set_rows/service_test.rs";
    let args = SetArguments {
        left: 0.into(),
        right: 1.into(),
        written_inputs: StepInputs(vec![0.into(), 1.into()]),
    };
    let left: &[&[u64]] = &[&[1, 8], &[1, 8], &[2, 9], &[2, 10]];
    let right: &[&[u64]] = &[&[1, 8], &[1, 8], &[2, 99]];
    for (label, call, rows) in [
        (
            "a_union_is_each_row_once",
            OperatorCall::Union(UnionArguments {
                left: 0.into(),
                right: 1.into(),
                extra: Vec::new(),
            }),
            vec![vec![1, 8], vec![2, 9], vec![2, 10], vec![2, 99]],
        ),
        (
            "an_intersection_is_a_whole_row_semi_probe",
            OperatorCall::Intersection(args.clone()),
            vec![vec![1, 8]],
        ),
        (
            "a_difference_is_a_whole_row_anti_probe",
            OperatorCall::Difference(args),
            vec![vec![2, 9], vec![2, 10]],
        ),
    ] {
        crate::cases::check(
            source,
            label,
            &rows,
            &hosted_rowset(&call, &[(2, left), (2, right)])?,
        );
    }
    let anti = OperatorCall::Antijoin(AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: vec!["0".to_owned().into()],
        right_on: vec!["1".to_owned().into()],
    });
    let matching: &[&[u64]] = &[&[99, 2]];
    let against_right = hosted_rowset(&anti, &[(2, left), (2, matching)])?;
    let against_empty = hosted_rowset(&anti, &[(2, left), (2, &[])])?;
    crate::cases::check(
        source,
        "an_antijoin_is_a_keyed_anti_probe_of_every_left_row",
        &(
            vec![vec![1, 8], vec![1, 8]],
            left.iter().map(|row| row.to_vec()).collect(),
        ),
        &(against_right, against_empty),
    );
    Ok(())
}

#[test]
fn operator_contract() {
    crate::cases::check_operator(
        &crate::cases::operator_calls(),
        crate::cases::sample!(Union, super::factory::new),
        crate::OperatorName::Union,
        &[0, 1, 0],
        crate::test_operations::schema(),
        crate::cases::Recipe::Columns(&[
            9, 8, 7, 6, 5, 4, 3, 2, 1, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9,
        ]),
    );
}
