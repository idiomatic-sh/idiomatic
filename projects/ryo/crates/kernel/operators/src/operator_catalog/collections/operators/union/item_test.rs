//! The original set-union consumes both inputs and retains first encounter order.
use super::types::{UnionColumns, UnionSource};
use crate::cases::Recipe;
use crate::kernels::concepts::union_kernel::interface::UnionKernelServicePort as _;
use crate::operator_catalog::concepts::output_binding::interface_test as outputs;
use crate::test_tables::{Store, TestTable};
use crate::{
    operands::types::StepInputs, operator_catalog::errors::OperatorFault,
    operator_catalog::types::AntijoinArguments, operator_catalog::types::OperatorCall,
    operator_catalog::types::OperatorName, operator_catalog::types::SetArguments,
    operator_catalog::types::UnionArguments, prepare::types::PlanInput, test_dispatch,
};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};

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
    let recorder = Recorder::default();
    let owner = crate::test_kernels::worker(crate::kernel_fixture::symbols(Off), recorder.clone());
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
    let result = outputs::union(&owner, &mut Store::<false>::default(), sources.as_slice())
        .union(
            &shape,
            UnionColumns::Restricted(&[1.into(), 0.into()]),
            &mut ryo_table::table::types::RowBuffer::default(),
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
    let owner = crate::test_kernels::worker(crate::kernel_fixture::symbols(Off), Off);
    let shape = test_dispatch::numeric_shape(2);
    let left = TestTable::from_rows(&shape, &[&[1, 2]]);
    let right = TestTable::from_rows(&test_dispatch::numeric_shape(3), &[&[3, 4, 5]]);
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
    let valid = outputs::union(&owner, &mut Store::<false>::default(), sources.as_slice())
        .union(
            &shape,
            UnionColumns::Restricted(&order[..2]),
            &mut ryo_table::table::types::RowBuffer::default(),
        )
        .expect("the right reader may have an extra column");
    assert_eq!(valid.rows_as_words(), [vec![1, 2], vec![5, 3]]);
    let outside = [0.into(), 3.into()];
    for columns in [&order[..1], &order[..], &outside[..]] {
        let result = outputs::union(&owner, &mut Store::<false>::default(), sources.as_slice())
            .union(
                &shape,
                UnionColumns::Restricted(columns),
                &mut ryo_table::table::types::RowBuffer::default(),
            );
        assert!(matches!(result, Err(OperatorFault::ShapeMismatch)));
    }
}

#[test]
fn union_validates_every_source_before_gathering_rows() {
    let owner = crate::test_kernels::worker(crate::kernel_fixture::symbols(Off), Off);
    let shape = test_dispatch::numeric_shape(2);
    let input = TestTable::from_rows(&shape, &[&[1, 2]]);
    let sources = [0, 1, 2].map(|ordinal| UnionSource {
        input: ordinal.into(),
        reader: input.reader(),
    });
    let order = [1.into(), 0.into(), 0.into(), 2.into()];
    let mut numbers = ryo_table::table::types::RowBuffer(vec![17_u32.into()]);
    let mut store = Store::<false>::default();
    let invalid = outputs::union(&owner, &mut store, sources.as_slice()).union(
        &shape,
        UnionColumns::Authored {
            width: 2.into(),
            columns: &order,
        },
        &mut numbers,
    );
    assert!(matches!(invalid, Err(OperatorFault::ShapeMismatch)));
    assert_eq!(numbers, [17_u32.into()]);
    for (inputs, expected) in [
        (&sources[..1], OperatorFault::MissingInput),
        (&sources[..], OperatorFault::ShapeMismatch),
        (&sources[1..], OperatorFault::ShapeMismatch),
    ] {
        let outcome = outputs::union(&owner, &mut store, inputs).union(
            &shape,
            UnionColumns::Restricted(&order[..2]),
            &mut numbers,
        );
        assert_eq!(outcome.err(), Some(expected));
        assert_eq!(numbers, [17_u32.into()]);
    }
}

#[test]
fn authored_union_keeps_the_mapping_for_each_surviving_input_when_an_earlier_one_is_empty() {
    let recorder = Recorder::default();
    let owner = crate::test_kernels::worker(crate::kernel_fixture::symbols(Off), recorder.clone());
    let shape = test_dispatch::numeric_shape(2);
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
    let mut numbers = ryo_table::table::types::RowBuffer::default();
    let mappings = [0.into(), 1.into(), 1.into(), 0.into()];
    let result = outputs::union(&owner, &mut store, sources.as_slice())
        .union(
            &shape,
            UnionColumns::Authored {
                width: 2.into(),
                columns: &mappings,
            },
            &mut numbers,
        )
        .expect("the second mapping belongs to the third source");
    assert_eq!(result.rows_as_words(), [vec![1, 2], vec![5, 7], vec![4, 3]]);
    let invalid = outputs::union(&owner, &mut store, sources.as_slice()).union(
        &shape,
        UnionColumns::Authored {
            width: 2.into(),
            columns: &mappings[..3],
        },
        &mut numbers,
    );
    assert!(matches!(invalid, Err(OperatorFault::ShapeMismatch)));
    let snapshot = recorder.snapshot().unwrap();
    let measured = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(measured["ryo_operators::operator_catalog::collections::operators::union::item::union_many"].calls, 2);
}

#[test]
fn physical_distinct() -> Result<(), OperatorFault> {
    let source = "crates/ryo/crates/operators/src/domain/physical_plan/collections/kernels/distinct/item_test.rs";

    crate::cases::check(
        source,
        "a_projection_dropping_repeats_runs_it",
        &true,
        &test_dispatch::project_entered("operators.kernel.project")?,
    );
    crate::cases::check(
        source,
        "a_projection_keeping_repeats_does_not_run_it",
        &false,
        &test_dispatch::entered_kernel(
            &crate::test_streams::all_selected(),
            &[(&test_dispatch::numeric_shape(1), &[&[3], &[3], &[7]])],
            &[&[3], &[3], &[7]],
            "operators.kernel.project",
        )?,
    );
    Ok(())
}

/// Compare both written associations over the same four hosted tables.
#[test]
fn union_succeeds() -> Result<(), OperatorFault> {
    let shape = test_dispatch::numeric_shape(1);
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
            crate::run_factory::empty_tree(),
            crate::kernel_fixture::symbols(Off),
            &steps,
            &vec![shape.clone(); 4],
            Vec::new(),
            Off,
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
fn domain_set_rows_service_test_succeeds() -> Result<(), OperatorFault> {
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
            &test_dispatch::hosted_rowset(&call, &[(2, left), (2, right)])?,
        );
    }
    let anti = OperatorCall::Antijoin(AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: vec!["0".to_owned().into()],
        right_on: vec!["1".to_owned().into()],
    });
    let matching: &[&[u64]] = &[&[99, 2]];
    let against_right = test_dispatch::hosted_rowset(&anti, &[(2, left), (2, matching)])?;
    let against_empty = test_dispatch::hosted_rowset(&anti, &[(2, left), (2, &[])])?;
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
        operator_sample!(Union, super::factory::new),
        OperatorName::Union,
        &[0, 1, 0],
        crate::test_operations::schema(),
        Recipe::Columns(&[9, 8, 7, 6, 5, 4, 3, 2, 1, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9]),
    );
}

#[test]
fn union_rejects_the_right_sources_in_the_wrong_order() {
    let failure = std::panic::catch_unwind(|| {
        crate::cases::check_operator(
            &crate::cases::operator_calls(),
            operator_sample!(Union, super::factory::new),
            OperatorName::Union,
            &[1, 0, 0],
            crate::test_operations::schema(),
            Recipe::Columns(&[9, 8, 7, 6, 5, 4, 3, 2, 1, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9]),
        );
    })
    .expect_err("written order must be preserved");
    assert!(
        failure
            .downcast_ref::<String>()
            .expect("source order mismatch")
            .contains("ordered producer references")
    );
}
