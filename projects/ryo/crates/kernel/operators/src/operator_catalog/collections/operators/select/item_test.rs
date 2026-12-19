//! Check physical read routing and original right-side column correspondence.
use crate::cases::Recipe;
use crate::test_tables::TestTable;
use crate::{
    compare::types::Comparator, compare::types::Function, compare::types::FunctionCall,
    compare::types::PlanConstant, compare::types::PlanExpression, compare::types::RowComparison,
    operands::types::SelectItem, operands::types::SelectedColumns,
    operator_catalog::errors::OperatorFault, operator_catalog::types::OperatorCall,
    operator_catalog::types::OperatorName, prepare::types::PlanInput, test_streams, test_worker,
};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};

/// Count actual opened column postings independently of the recorded kernel event.
fn selected(call: OperatorCall, expected_rows: &[u64]) -> Result<(bool, usize), OperatorFault> {
    let recorder = Recorder::default();
    let mut work = test_streams::file(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[(call, vec![test_streams::relation()])],
        &["alpha", "beta"],
        [("alpha", 2), ("beta", 3), ("alpha", 7)],
        recorder.clone(),
    )?;
    let found = test_streams::output(&mut work, 0)?;
    assert_eq!(
        found.iter().map(|row| row[0]).collect::<Vec<_>>(),
        expected_rows
    );
    let [table] = work.input.tables.as_slice() else {
        panic!("one original relation")
    };
    let postings = table
        .reader()
        .postings()
        .iter()
        .filter(|index| index.get().is_some())
        .count();
    let counts = recorder.snapshot().expect("kernel spans closed");
    let entered = counts.threads[&std::thread::current().id()]
        .points
        .contains_key("operators.kernel.select");
    Ok((entered, postings))
}
#[test]
fn physical_lookup() -> Result<(), OperatorFault> {
    let source = "crates/ryo/crates/operators/src/domain/physical_plan/collections/kernels/lookup/item_test.rs";
    crate::cases::check(
        source,
        "a_lookup_runs_it",
        &(true, 1),
        &selected(test_streams::equals("name", "alpha"), &[0, 2])?,
    );
    crate::cases::check(
        source,
        "a_filter_does_not_run_it",
        &(true, 0),
        &selected(test_streams::all_selected(), &[0, 1, 2])?,
    );
    Ok(())
}
#[test]
fn physical_filter() -> Result<(), OperatorFault> {
    let source = "crates/ryo/crates/operators/src/domain/physical_plan/collections/kernels/filter/item_test.rs";
    crate::cases::check(
        source,
        "a_lookup_runs_it",
        &(true, 1),
        &selected(test_streams::equals("name", "beta"), &[1])?,
    );
    crate::cases::check(
        source,
        "an_extension_does_not_run_it",
        &false,
        &crate::test_dispatch::extend_entered("operators.kernel.select")?,
    );
    Ok(())
}

const EQUALITY_JOIN: &str = "crates/ryo/crates/operators/src/domain/equality_join/service_test.rs";
#[test]
fn domain_equality_join_service_test_succeeds() -> Result<(), OperatorFault> {
    let shapes = [
        crate::test_dispatch::numeric_shape(2),
        crate::test_dispatch::numeric_shape(6),
    ];
    let tables = || {
        vec![
            TestTable::from_rows(&shapes[0], &[&[9, 7], &[4, 8]]),
            TestTable::from_rows(
                &shapes[1],
                &[
                    &[51, 9, 4, 7, 15, 67],
                    &[52, 4, 9, 8, 19, 73],
                    &[53, 9, 9, 7, 20, 91],
                ],
            ),
        ]
    };
    let view = test_streams::project(&["2", "5"]);
    let joined = test_streams::join("0", "2", &[("origin", "l", "0"), ("value", "r", "5")]);
    let mut work = test_worker::restore_graph(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[
            (&view, &[PlanInput::Relation(1.into())]),
            (&joined, &[test_streams::relation(), test_streams::node(0)]),
        ],
        &shapes,
        tables(),
        Off,
    )?;
    crate::cases::check(
        EQUALITY_JOIN,
        "a_join_places_right_columns_through_its_view",
        &vec![vec![9, 73], vec![9, 91], vec![4, 67]],
        &test_streams::output(&mut work, 1)?,
    );
    let mut unprojected = test_worker::restore(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &test_streams::join("1", "3", &[("ref", "r", "0")]),
        [test_streams::relation(), PlanInput::Relation(1.into())],
        &shapes,
        tables(),
        Off,
    )?;
    crate::cases::check(
        EQUALITY_JOIN,
        "a_column_past_the_view_is_where_it_is",
        &vec![vec![51], vec![53], vec![52]],
        &test_streams::output(&mut unprojected, 0)?,
    );
    let recorder = Recorder::default();
    let mut unseeded = test_worker::restore(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &test_streams::join("0", "1", &[("origin", "l", "0"), ("right", "r", "0")]),
        [test_streams::relation(), PlanInput::Relation(1.into())],
        &shapes,
        tables(),
        recorder.clone(),
    )?;
    let rows = test_streams::output(&mut unseeded, 0)?;
    let record = recorder.snapshot().expect("ordinary join closed");
    let points = &record.threads[&std::thread::current().id()].points;
    crate::cases::check(
        EQUALITY_JOIN,
        "a_join_over_no_closure_probes_as_the_join",
        &(vec![vec![9, 51], vec![9, 53], vec![4, 52]], true, false),
        &(
            rows,
            points.contains_key("operators.kernel.select"),
            points.contains_key("operators.kernel.closure"),
        ),
    );
    Ok(())
}

const SELECT_SOURCE: &str =
    "crates/ryo/crates/execution/src/inbound/use_cases/execution/use_case_test/select/test.rs";

fn comparison(
    comparator: Comparator,
    left: PlanExpression,
    right: PlanExpression,
) -> PlanExpression {
    PlanExpression::Compare(RowComparison {
        comparator,
        left: Box::new(left),
        right: Box::new(right),
    })
}
fn function(function: Function, arguments: Vec<PlanExpression>) -> PlanExpression {
    PlanExpression::Call(FunctionCall {
        function,
        arguments,
    })
}
fn numeric_selection(
    values: &[&[u64]],
    column: &str,
    op: Comparator,
    threshold: PlanConstant,
    kept: bool,
) -> Result<Vec<Vec<u64>>, OperatorFault> {
    let expression = comparison(
        op,
        test_streams::column(column),
        PlanExpression::Literal(threshold),
    );
    let OperatorCall::Select(mut select) = test_streams::select(expression) else {
        panic!("expected a select")
    };
    if kept {
        select.columns = SelectedColumns::Items(
            vec![SelectItem {
                name: "0".to_owned().into(),
                value: test_streams::column("0"),
            }]
            .into(),
        );
    }
    let width = values.first().expect("original number table").len();
    let shape = crate::test_dispatch::numeric_shape(width);
    let mut worker = test_worker::restore(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &OperatorCall::Select(select),
        [PlanInput::Hosted(0.into())],
        std::slice::from_ref(&shape),
        vec![],
        Off,
    )?;
    worker.input.hosted = vec![TestTable::from_rows(&shape, values)];
    test_streams::output(&mut worker, 0)
}
#[test]
fn select_succeeds() -> Result<(), OperatorFault> {
    crate::cases::check(
        SELECT_SOURCE,
        "rows_that_satisfy_the_comparison_remain",
        &vec![vec![2], vec![3]],
        &numeric_selection(
            &[&[1], &[2], &[3]],
            "0",
            Comparator::Greater,
            test_streams::number(1),
            false,
        )?,
    );
    crate::cases::check(
        SELECT_SOURCE,
        "filtering_and_keeping_columns_is_one_step",
        &vec![vec![2], vec![3]],
        &numeric_selection(
            &[&[1, 10], &[2, 20], &[3, 30]],
            "1",
            Comparator::Greater,
            test_streams::number(10),
            true,
        )?,
    );
    text_selections()
}

fn text_selections() -> Result<(), OperatorFault> {
    let fixture_words = crate::kernel_fixture::symbols(Off);
    let class = test_streams::column("class");
    let pascal = function(Function::Pascal, vec![test_streams::column("package")]);
    let suffix = test_streams::literal("Service");
    let name = function(Function::Concat, vec![pascal.clone(), suffix.clone()]);
    let all = [
        ["TodosService", "todos"],
        ["TodoListsService", "todo_lists"],
        ["BillingManager", "billing"],
    ];
    for (label, expression, expected) in [
        (
            "a_column_is_compared_with_a_function_of_another_column_row_by_row",
            comparison(Comparator::Equal, class.clone(), name.clone()),
            &all[..2],
        ),
        (
            "a_function_of_a_column_is_unequal_to_another_column_row_by_row",
            comparison(Comparator::NotEqual, name.clone(), class.clone()),
            &all[2..],
        ),
        (
            "starts_with_and_ends_with_take_columns_literals_and_functions",
            function(Function::EndsWith, vec![class.clone(), suffix]),
            &all[..2],
        ),
        (
            "starts_with_takes_a_function_of_a_column",
            function(Function::StartsWith, vec![class.clone(), pascal]),
            &all[..],
        ),
        (
            "ends_with_takes_a_function_on_its_left",
            function(Function::EndsWith, vec![name, class]),
            &all[..2],
        ),
    ] {
        let mut dictionary = fixture_words.layer(&FrozenDictionary::default());
        let shape = Shape::from(
            ["class", "package"]
                .map(|spelling| ShapeColumn {
                    name: spelling.to_owned().into(),
                    kind: CellKind::Symbol,
                })
                .to_vec(),
        );
        let rows = all.map(|row| {
            row.map(|text| {
                u64::from(u32::from(
                    fixture_words.intern(&mut dictionary, text.as_bytes().into()),
                ))
            })
        });
        let table = TestTable::from_rows(&shape, &rows.each_ref().map(<[_; 2]>::as_slice));
        let mut worker = test_worker::using_dictionary(
            crate::run_factory::empty_tree(),
            crate::kernel_fixture::symbols(Off),
            &[(
                &test_streams::select(expression),
                &[PlanInput::Hosted(0.into())],
            )],
            &[shape],
            vec![],
            Off,
            dictionary,
        )?;
        worker.input.hosted = vec![table];
        let actual = test_streams::output(&mut worker, 0)?
            .iter()
            .map(|row| {
                row.iter()
                    .map(|&id| test_streams::text(&mut worker, id))
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>();
        let expected = expected
            .iter()
            .map(|row| row.map(|text| text.as_bytes().to_vec()).to_vec())
            .collect::<Vec<_>>();
        crate::cases::check(SELECT_SOURCE, label, &expected, &actual);
    }
    Ok(())
}
#[test]
fn select_refuses() {
    crate::cases::check(
        SELECT_SOURCE,
        "an_unbound_select_parameter_is_refused",
        &Err(OperatorFault::WrongBinding),
        &numeric_selection(
            &[&[1], &[2], &[3]],
            "0",
            Comparator::Equal,
            PlanConstant::Absent,
            false,
        ),
    );
}

#[test]
fn domain_select_service_test_succeeds() -> Result<(), OperatorFault> {
    let OperatorCall::Select(mut select) = test_streams::all_selected() else {
        panic!("expected Select")
    };
    select.columns = SelectedColumns::Items(
        ["2", "0", "2"]
            .map(|name| SelectItem {
                name: name.to_owned().into(),
                value: test_streams::column(name),
            })
            .to_vec()
            .into(),
    );
    let actual = crate::test_dispatch::hosted_rowset(
        &OperatorCall::Select(select),
        &[(3, &[&[10, 11, 12], &[20, 21, 22]])],
    )?;
    crate::cases::check(
        "crates/ryo/crates/operators/src/domain/select/service_test.rs",
        "a_select_keeps_its_columns_in_the_order_named",
        &vec![vec![12, 10, 12], vec![22, 20, 22]],
        &actual,
    );
    Ok(())
}

mod native;

#[test]
fn operator_contract() {
    crate::cases::check_operator(
        &crate::cases::operator_calls(),
        operator_sample!(Select, super::factory::new),
        OperatorName::Select,
        &[0],
        crate::test_operations::schema(),
        Recipe::Read,
    );
}
