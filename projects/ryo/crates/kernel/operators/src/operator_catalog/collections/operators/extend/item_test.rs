//! Preserve input cells when a constant suffix is written to the worker's prefix writer.
use crate::{
    ExtendArguments, ExtendedValue, OperatorCall, PlanConstant, PlanNumber,
    test_dispatch::hosted_rowset,
};

#[test]
fn domain_append_service_test_succeeds() {
    let call = OperatorCall::Extend(ExtendArguments {
        from: 0.into(),
        values: vec![ExtendedValue {
            name: "tail".to_owned().into(),
            value: PlanConstant::Number(PlanNumber::Whole(5.into())),
        }],
    });
    let actual = hosted_rowset(&call, &[(2, &[&[2, 2]])]).unwrap();
    crate::cases::check(
        "crates/ryo/crates/operators/src/domain/append/service_test.rs",
        "append_preserves_duplicate_row_values_and_suffix_order",
        &vec![vec![2, 2, 5]],
        &actual,
    );
}

#[test]
fn physical_extend() -> Result<(), crate::OperatorFault> {
    let source = "crates/ryo/crates/operators/src/domain/physical_plan/collections/kernels/extend/item_test.rs";

    crate::cases::check(
        source,
        "an_extension_runs_it",
        &true,
        &crate::test_dispatch::extend_entered("operators.kernel.extend")?,
    );
    crate::cases::check(
        source,
        "a_projection_does_not_run_it",
        &false,
        &crate::test_dispatch::project_entered("operators.kernel.extend")?,
    );
    Ok(())
}

const ARCHIVE: &str =
    "crates/ryo/crates/execution/src/inbound/use_cases/execution/use_case_test/extend/test.rs";
fn appending(
    cells: &[&[u64]],
    left: PlanConstant,
    right: PlanConstant,
) -> Result<
    crate::test_worker::Work<
        instrumentation::Off,
        impl ryo_tree::tree_read::interface::TreeReadServicePort + use<>,
        impl ryo_symbols::intern::interface::InternServicePort + use<>,
        impl ryo_operators::prefix::interface::PrefixServicePort + use<>,
    >,
    crate::OperatorFault,
> {
    let schema = crate::test_dispatch::numeric_shape(1);
    let source = crate::test_tables::TestTable::from_rows(&schema, cells);
    let mut work = crate::test_worker::restore(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(instrumentation::Off),
        &crate::test_streams::extend(vec![("literal", left), ("bound", right)]),
        [crate::PlanInput::Hosted(0.into())],
        &[schema],
        vec![],
        instrumentation::Off,
    )?;
    work.input.hosted = vec![source];
    Ok(work)
}
#[test]
fn extend_succeeds() -> Result<(), crate::OperatorFault> {
    let mut nums = appending(
        &[&[1]],
        crate::test_streams::number(1),
        crate::test_streams::number(7),
    )?;
    let schema = |work: &crate::test_worker::Work<instrumentation::Off, _, _, _>| {
        crate::prepare::service::shape(&work.plan, work.node)
            .as_ref()
            .iter()
            .map(|field| field.kind)
            .collect::<Vec<_>>()
    };
    crate::cases::check(
        ARCHIVE,
        "appends_columns",
        &(
            vec![ryo_table::table::types::CellKind::Number; 3],
            vec![vec![1, 1, 7]],
        ),
        &(schema(&nums), crate::test_streams::output(&mut nums, 0)?),
    );
    let here = PlanConstant::Text("here".to_owned().into());
    let mut words = appending(&[&[1], &[2]], here.clone(), here)?;
    let rows = crate::test_streams::output(&mut words, 0)?;
    let stored = rows
        .iter()
        .map(|row| {
            let [n, left, right] = row.as_slice() else {
                panic!("three original values")
            };
            (
                *n,
                *left == *right,
                crate::test_streams::text(&mut words, *left),
            )
        })
        .collect::<Vec<_>>();
    crate::cases::check(
        ARCHIVE,
        "a_text_is_appended_as_a_name",
        &(
            vec![
                ryo_table::table::types::CellKind::Number,
                ryo_table::table::types::CellKind::Symbol,
                ryo_table::table::types::CellKind::Symbol,
            ],
            vec![(1, true, b"here".to_vec()), (2, true, b"here".to_vec())],
        ),
        &(schema(&words), stored),
    );
    Ok(())
}
#[test]
fn extend_refuses() {
    let result = appending(
        &[&[1]],
        crate::test_streams::number(1),
        PlanConstant::Absent,
    )
    .and_then(|mut work| crate::test_streams::output(&mut work, 0));
    crate::cases::check(
        ARCHIVE,
        "an_unbound_extend_parameter_is_refused",
        &Err(crate::OperatorFault::WrongBinding),
        &result,
    );
}

#[test]
fn operator_contract() {
    crate::cases::check_operator(
        &crate::cases::operator_calls(),
        crate::cases::sample!(Extend, super::factory::new),
        crate::OperatorName::Extend,
        &[0],
        crate::cases::appended(&[("extra", ryo_table::table::types::CellKind::Symbol)]),
        crate::cases::Recipe::Read,
    );
}
