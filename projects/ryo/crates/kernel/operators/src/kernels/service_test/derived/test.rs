//! Derived requests now bind to a typed kernel and borrow the worker's equality postings.
#![cfg(test)]
use crate::active_kernel::interface::ActiveKernelSessionServicePort as _;
use crate::operator_catalog::concepts::operator_bindings;
use crate::prepare::concepts::logical_program::interface::LogicalProgramServicePort as _;
use crate::prepare::types::LogicalProgram;
use crate::prepare::types::PreparedNode;
use crate::prepare::types::PreparedOverview;
use crate::run::interface::RunServicePort as _;
use crate::run::types::TestFrame;
use crate::test_tables::TestTable;
use crate::{
    cases, kernels::types::KernelRun, operator_catalog::errors::NoColumnNamedFault,
    operator_catalog::errors::OperatorFault,
    operator_catalog::interface::OperatorCatalogServicePort as _,
    operator_catalog::types::OperatorCall, operator_catalog::types::OperatorName,
    operator_catalog::types::OrderArguments, prepare::interface::PrepareServicePort as _,
    prepare::types::LogicalNode, prepare::types::PlanInput, prepare::types::PlanInputList,
    prepare::types::StepScope, run::types::NodeTable, test_dispatch, test_streams, test_worker,
};
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table_read::interface::TableReadServicePort as _;
use std::cell::OnceCell;

const PREPARATION: &str = "crates/ryo/crates/derived/src/domain/preparation/service_test.rs";
const METADATA: &str =
    "crates/ryo/crates/derived/src/domain/contract/types/prepared_derived/value_test.rs";
const PREPARE: &str =
    "crates/ryo/crates/derived/src/inbound/use_cases/prepare_derived/use_case_test.rs";
const BUILD: &str = "crates/ryo/crates/derived/src/inbound/use_cases/build/use_case_test.rs";
const DISPATCH: &str = "crates/ryo/crates/derived/src/domain/dispatch/service_test.rs";
const VIEW: &str = "crates/ryo/crates/derived/src/inbound/use_cases/view/use_case_test.rs";

#[test]
fn prepared_and_refused_metadata() {
    let shape = test_dispatch::numeric_shape(1);
    let valid = test_streams::project(&["0"]);
    let invalid = test_streams::project(&["3"]);
    let binary = test_streams::join("0", "0", &[("left", "l", "0")]);
    let relation = test_streams::relation();
    let one = [relation];
    let builder = crate::prepare::concepts::logical_program::factory::new(Off);
    let mut program = LogicalProgram::default();
    builder.input(&mut program, relation, shape.clone());
    let [first, second, _third] = [&valid, &invalid, &binary].map(|call| {
        builder.node(
            &mut program,
            LogicalNode {
                call,
                inputs: PlanInputList(&one),
                scope: StepScope::PerFile,
            },
        )
    });
    builder.emit(&mut program, 0.into(), first, 0.into());
    builder.emit(&mut program, 1.into(), second, 0.into());
    let mut dictionary = crate::kernel_fixture::symbols(Off).layer(&FrozenDictionary::default());
    let plan = crate::run_factory::planner(
        test_worker::kernels(crate::kernel_fixture::symbols(Off), Off),
        crate::kernel_fixture::symbols(Off),
        crate::run_factory::relation_catalog(Off),
        crate::run_factory::prefix_compiler(crate::kernel_fixture::symbols(Off), Off),
        Off,
    )
    .prepare(&program, &[], &mut dictionary)
    .unwrap();
    let catalog = crate::operator_catalog::factory::new(operator_bindings::factory::new(Off), Off);
    cases::check(
        PREPARATION,
        "the_kind_names_the_request_variant",
        &OperatorName::Project,
        &catalog.name(PreparedNode::from((&plan, first)).call),
    );
    assert_eq!(PreparedNode::from((&plan, first)).sources.len(), 1);
    for (origin, label) in [
        (PREPARATION, "a_request_on_a_present_column_prepares"),
        (METADATA, "valid_metadata_answers_the_schemas"),
        (PREPARE, "a_request_on_a_present_column_keeps_its_schema"),
    ] {
        cases::check(
            origin,
            label,
            &shape,
            PreparedNode::from((&plan, first)).shape,
        );
    }
    let stored = &PreparedOverview::from(&plan)
        .refused
        .iter()
        .find(|rule| u32::from(rule.rule) == 1)
        .unwrap()
        .fault;
    let expected = OperatorFault::NoColumnNamed(Box::new(NoColumnNamedFault {
        name: "3".to_owned().into(),
        shape: shape.clone(),
    }));
    for (origin, label) in [
        (
            METADATA,
            "a_stored_metadata_fault_is_returned_by_validation",
        ),
        (
            PREPARATION,
            "a_request_on_an_absent_column_stores_the_fault",
        ),
        (
            PREPARE,
            "a_request_on_an_absent_column_is_refused_on_validation",
        ),
    ] {
        cases::check(origin, label, &expected, stored);
    }
    cases::check(
        PREPARATION,
        "a_request_that_needs_two_inputs_refuses_with_one",
        &Err(OperatorFault::MissingInput),
        &catalog.shape(&binary, &[&shape]),
    );
}

#[test]
fn borrowed_equality_postings() {
    let shape = test_dispatch::numeric_shape(1);
    let input = TestTable::from_rows(&shape, &[&[4], &[5]]);
    let call = test_streams::project(&["0"]);
    let mut work = test_worker::restore(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &call,
        [PlanInput::Relation(0.into())],
        &[shape],
        vec![input],
        Off,
    )
    .unwrap();
    let NodeTable::Materialized(output) = test_worker::execute(&mut work).unwrap() else {
        panic!("expected both rows")
    };
    let reader = output.reader();
    let postings = |word| {
        reader
            .rows_of(0.into(), word)
            .0
            .iter()
            .copied()
            .map(u32::from)
            .collect::<Vec<_>>()
    };
    assert_eq!(postings(6.into()), Vec::<u32>::new());
    assert!(std::ptr::eq(
        reader.rows_of(0.into(), 4.into()).0,
        reader.rows_of(0.into(), 4.into()).0
    ));
    cases::check(
        BUILD,
        "an_equality_request_builds_a_payload",
        &vec![0],
        &postings(4.into()),
    );
    for (source, label) in [
        (DISPATCH, "an_equality_build_is_viewed_as_its_index"),
        (VIEW, "an_equality_payload_is_viewed_as_its_index"),
    ] {
        cases::check(
            source,
            label,
            &[vec![0], vec![1]],
            &[postings(4.into()), postings(5.into())],
        );
    }
}

#[test]
fn mismatched_recipe_preserves_the_output_slot() {
    let (shape, first, last) = super::super::unary();
    let one = [test_streams::relation()];
    let two = [one[0], one[0]];
    let input = TestTable::from_rows(&shape, &[&[4], &[5]]);
    let mut work = test_worker::restore_graph(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[(&first, &one), (&last, &two)],
        &[shape],
        vec![input],
        Off,
    )
    .unwrap();
    let binding = work.plan.as_ref().nodes[0].binding.as_ref().unwrap();
    let frame_slots = [const { OnceCell::new() }; 2];
    let TestFrame { driver, buffers } = work.worker.split_frame();
    for (origin, label) in [
        (DISPATCH, "inputs_of_another_kind_are_the_wrong_operation"),
        (BUILD, "inputs_of_another_kind_are_the_wrong_operation"),
        (VIEW, "a_payload_of_another_kind_is_the_wrong_operation"),
    ] {
        let kernels = test_worker::kernels(crate::kernel_fixture::symbols(Off), Off);
        let run = KernelRun {
            program: &work.plan,
            node: work.node,
            excluded: None,
            frame_slots: &frame_slots,
            rows_in: 7_u64.into(),
            output: NodeTable::Absent,
        };
        let result = crate::kernels::service_test::open(
            &kernels,
            driver,
            &mut work.input,
            &mut work.context,
            buffers,
            run,
        )
        .kernel(binding);
        cases::check(
            origin,
            label,
            &Err(OperatorFault::WrongOperation),
            &result.answer,
        );
        assert_eq!(result.rows_in, 7_u64.into());
        assert!(matches!(result.output, NodeTable::Absent));
    }
}

#[test]
fn positions_of_a_partition_stay_in_source_order() {
    let order = OperatorCall::Order(OrderArguments {
        from: 0.into(),
        keys: vec!["0".to_owned().into()],
        by: vec![crate::operands::types::OrderComparison {
            column: "1".to_owned().into(),
            kind: crate::operands::types::OrderKind::Number,
            direction: crate::operands::types::SortDirection::Ascending,
        }],
        position: "1".to_owned().into(),
        rank: "rank".to_owned().into(),
        step: "step".to_owned().into(),
    });
    let shape = test_dispatch::numeric_shape(2);
    let data = TestTable::from_rows(&shape, &[&[4, 9], &[9, 0], &[9, 1], &[9, 2], &[4, 3]]);
    let mut work = test_worker::restore(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &order,
        [test_streams::relation()],
        &[shape],
        vec![data],
        Off,
    )
    .unwrap();
    assert_eq!(
        PreparedNode::from((&work.plan, work.node))
            .shape
            .as_ref()
            .len(),
        4
    );
    let NodeTable::Materialized(result) = test_worker::execute(&mut work).unwrap() else {
        panic!("expected ordered rows")
    };
    let ranked = result
        .rows_as_words()
        .into_iter()
        .enumerate()
        .filter(|(_, row)| row[0] == 4)
        .map(|(at, row)| (at, row[2]))
        .collect::<Vec<_>>();
    cases::check(
        "crates/ryo/crates/derived/src/domain/contract/types/derived_payload/value_test.rs",
        "a_partition_order_payload_reports_the_capacity_of_its_order",
        &vec![(0, 1), (4, 0)],
        &ranked,
    );
}
