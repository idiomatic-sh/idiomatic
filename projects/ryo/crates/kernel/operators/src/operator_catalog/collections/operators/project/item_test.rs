//! Project through a real prepared worker including a repeated column and first bad name.
use crate::cases::Recipe;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::test_tables::{TestTable, TestWriter};
use crate::{
    operands::types::CountedRows, operands::types::StepInputs,
    operator_catalog::errors::NoColumnNamedFault, operator_catalog::errors::OperatorFault,
    operator_catalog::types::AntijoinArguments, operator_catalog::types::GroupCountArguments,
    operator_catalog::types::OperatorCall, operator_catalog::types::OperatorName,
    operator_catalog::types::ProjectArguments, operator_catalog::types::SetArguments,
    operator_catalog::types::UnionArguments, prepare::types::PlanInput, run::types::NodeTable,
    test_dispatch, test_worker,
};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, RowNumber, ShapeColumn};
use ryo_table::table_write::interface::TableWriteServicePort as _;

const SOURCE: &str = "crates/ryo/crates/operators/src/domain/project/service_test.rs";
fn project(ordinals: &[u32]) -> Result<Vec<Vec<u64>>, OperatorFault> {
    let shape = Shape::from(vec![
        ShapeColumn {
            name: "0".to_owned().into(),
            kind: CellKind::Number,
        },
        ShapeColumn {
            name: "1".to_owned().into(),
            kind: CellKind::Number,
        },
    ]);
    let table = TestTable::from_rows(&shape, &[&[7, 9]]);
    let call = OperatorCall::Project(ProjectArguments {
        from: 0.into(),
        columns: ordinals
            .iter()
            .map(|number| number.to_string().into())
            .collect(),
    });
    let recorder = Recorder::default();
    let mut work = test_worker::restore(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &call,
        [PlanInput::Relation(0.into())],
        &[shape],
        vec![table],
        recorder.clone(),
    )?;
    let NodeTable::Materialized(projected) = test_worker::execute(&mut work)? else {
        panic!("expected one projected row")
    };
    let snapshot = recorder.snapshot().expect("worker measurements");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(
        points["ryo_operators::operator_catalog::collections::operators::project::item::project"]
            .calls,
        1
    );
    Ok(projected.rows_as_words())
}
#[test]
fn domain_project_service_test_succeeds() {
    crate::cases::check(
        SOURCE,
        "duplicate_columns_preserve_order",
        &vec![vec![9, 7, 9]],
        &project(&[1, 0, 1]).unwrap(),
    );
}
#[test]
fn domain_project_service_test_refuses() {
    let Err(OperatorFault::NoColumnNamed(detail)) = project(&[0, 3, 2]) else {
        panic!("expected the first missing column")
    };
    let name = detail.name;
    crate::cases::check(
        SOURCE,
        "first_missing_column_is_reported",
        &"3",
        &name.as_ref(),
    );
}

const ROWSETS: &str =
    "crates/ryo/crates/execution/src/inbound/use_cases/execution/use_case_test/rowsets/test.rs";

fn projection(columns: &[u32]) -> OperatorCall {
    OperatorCall::Project(ProjectArguments {
        from: 0.into(),
        columns: columns.iter().map(|n| n.to_string().into()).collect(),
    })
}

fn anti(key: u32) -> OperatorCall {
    OperatorCall::Antijoin(AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: vec![key.to_string().into()],
        right_on: vec!["0".to_owned().into()],
    })
}

fn binary() -> [OperatorCall; 3] {
    let args = SetArguments {
        left: 0.into(),
        right: 1.into(),
        written_inputs: StepInputs(vec![0.into(), 1.into()]),
    };
    [
        OperatorCall::Union(UnionArguments {
            left: 0.into(),
            right: 1.into(),
            extra: Vec::new(),
        }),
        OperatorCall::Intersection(args.clone()),
        OperatorCall::Difference(args),
    ]
}

fn count() -> OperatorCall {
    OperatorCall::GroupCount(GroupCountArguments {
        from: 0.into(),
        keys: vec!["0".to_owned().into()],
        count: "count".to_owned().into(),
        distinct: CountedRows::Every,
    })
}

#[test]
fn rowsets_succeeds() {
    let keyed: &[(usize, &[&[u64]])] = &[(2, &[&[1, 10], &[1, 20], &[2, 30]])];
    let sets: &[(usize, &[&[u64]])] = &[(1, &[&[1], &[2]]), (1, &[&[2], &[3]])];
    let [union, intersection, difference] = binary();
    for (label, call, sources, wanted) in [
        (
            "project_keeps_one_column_and_drops_repeats",
            projection(&[0]),
            keyed,
            vec![vec![1], vec![2]],
        ),
        (
            "zero_column_distinct_projection_keeps_one_row",
            projection(&[]),
            keyed,
            vec![vec![]],
        ),
        (
            "union_keeps_exact_distinct_rows",
            union.clone(),
            sets,
            vec![vec![1], vec![2], vec![3]],
        ),
        (
            "zero_column_union_keeps_one_distinct_empty_row",
            union,
            &[(0, &[&[][..], &[]][..]), (0, &[&[][..]][..])],
            vec![vec![]],
        ),
        (
            "intersection_keeps_exact_shared_rows",
            intersection,
            sets,
            vec![vec![2]],
        ),
        (
            "difference_keeps_exact_left_only_rows",
            difference,
            sets,
            vec![vec![1]],
        ),
        (
            "antijoin_keeps_exact_unmatched_left_row",
            anti(0),
            &[(2, &[&[1, 10][..], &[2, 20]][..]), (1, &[&[1][..]][..])],
            vec![vec![2, 20]],
        ),
        (
            "a_key_the_right_holds_is_not_absent",
            anti(0),
            &[(1, &[&[2][..]][..]), (1, &[&[1][..], &[2]][..])],
            vec![],
        ),
        (
            "a_key_the_right_lacks_is_absent",
            anti(0),
            &[(1, &[&[9][..]][..]), (1, &[&[1][..], &[2]][..])],
            vec![vec![9]],
        ),
        (
            "changing_the_second_population_changes_exact_antijoin_output",
            anti(0),
            &[(1, &[&[2][..]][..]), (1, &[&[1][..]][..])],
            vec![vec![2]],
        ),
        (
            "count_keeps_one_row_per_group_and_exact_sizes",
            count(),
            keyed,
            vec![vec![1, 2], vec![2, 1]],
        ),
    ] {
        crate::cases::check(
            ROWSETS,
            label,
            &wanted,
            &test_dispatch::hosted_rowset(&call, sources).unwrap(),
        );
    }
}

/// Main's bag projection is a table gather. Build 139's Project always deduplicates.
#[test]
fn storage_gather_retains_the_multiplicity_of_the_former_bag_projection() {
    let table = TestTable::from_rows(
        &test_dispatch::numeric_shape(2),
        &[&[1, 10], &[1, 20], &[2, 30]],
    );
    let rows = [0, 1, 2].map(RowNumber::from);
    for (label, columns, expected) in [
        (
            "project_keeps_repeats_when_asked_to",
            vec![ColumnNumber::from(0)],
            vec![vec![1], vec![1], vec![2]],
        ),
        (
            "zero_column_projection_keeps_all_three_rows",
            vec![],
            vec![vec![], vec![], vec![]],
        ),
    ] {
        let mut writer = TestWriter::new(&test_dispatch::numeric_shape(columns.len()));
        RowWriteServicePort::gather(
            &mut writer,
            table.reader().gathered(&rows, &columns),
            rows.len().into(),
        );
        crate::cases::check(ROWSETS, label, &expected, &writer.finish().rows_as_words());
    }
}

#[test]
fn rowsets_refuses() {
    let [union, intersection, difference] = binary();
    // Build 139 projects each leaf by the left names: an extra right column is accepted.
    // With the sides reversed a required name is absent, and only then must union refuse.
    let wider = [(1, &[&[1][..], &[2]][..]), (2, &[&[1, 2][..]][..])];
    assert_eq!(
        test_dispatch::hosted_rowset(&union, &wider).unwrap(),
        [vec![1], vec![2]]
    );
    let error = test_dispatch::hosted_rowset(&union, &[wider[1], wider[0]]).unwrap_err();
    let OperatorFault::NoColumnNamed(detail) = error else {
        panic!("expected missing right column")
    };
    let NoColumnNamedFault { name, shape } = *detail;
    assert_eq!(shape, test_dispatch::numeric_shape(1));
    crate::cases::check(
        ROWSETS,
        "union_refuses_unlike_columns",
        &"1",
        &name.as_ref(),
    );
    for (label, call) in [
        ("intersection_refuses_unlike_columns", intersection),
        ("difference_refuses_unlike_columns", difference),
    ] {
        crate::cases::check(
            ROWSETS,
            label,
            &OperatorFault::ShapeMismatch,
            &test_dispatch::hosted_rowset(&call, &[(1, &[&[1], &[2]]), (2, &[&[1, 2]])])
                .unwrap_err(),
        );
    }
    for (label, operation, requested_name) in [
        ("project_refuses_its_missing_column", projection(&[5]), "5"),
        ("antijoin_refuses_exact_missing_key_column", anti(4), "4"),
    ] {
        let inputs: &[(usize, &[&[u64]])] = &[(2, &[&[1, 10], &[2, 20]]), (1, &[&[1]])];
        let used = if requested_name == "5" {
            &inputs[..1]
        } else {
            inputs
        };
        let OperatorFault::NoColumnNamed(hosted_detail) =
            test_dispatch::hosted_rowset(&operation, used).unwrap_err()
        else {
            panic!("wrong missing-column fault")
        };
        let NoColumnNamedFault {
            name: missing,
            shape: actual,
        } = *hosted_detail;
        assert_eq!(actual, test_dispatch::numeric_shape(2));
        crate::cases::check(ROWSETS, label, &requested_name, &missing.as_ref());
    }
    let mut work = test_worker::restore(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &count(),
        [PlanInput::Relation(0.into())],
        &[test_dispatch::numeric_shape(1)],
        vec![],
        Off,
    )
    .unwrap();
    crate::cases::check(
        ROWSETS,
        "count_requires_its_real_provider",
        &OperatorFault::NotRun,
        &test_worker::execute(&mut work).unwrap_err(),
    );
}

#[test]
fn physical_project() -> Result<(), OperatorFault> {
    let source = "crates/ryo/crates/operators/src/domain/physical_plan/collections/kernels/project/item_test.rs";

    crate::cases::check(
        source,
        "a_projection_runs_it",
        &true,
        &test_dispatch::project_entered("operators.kernel.project")?,
    );
    crate::cases::check(
        source,
        "a_union_does_not_run_it",
        &false,
        &test_dispatch::union_entered("operators.kernel.project")?,
    );
    Ok(())
}

#[test]
fn operator_contract() {
    crate::cases::check_operator(
        &crate::cases::operator_calls(),
        operator_sample!(Project, super::factory::new),
        OperatorName::Project,
        &[0],
        crate::cases::projected(&[("key", CellKind::Number), ("node", CellKind::Node)]),
        Recipe::Columns(&[3, 0]),
    );
}
