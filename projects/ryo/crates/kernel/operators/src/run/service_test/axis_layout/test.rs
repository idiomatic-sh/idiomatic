//! The original four `SemanticChild` rows with shared inputs, empty starts and typed output.
#![cfg(test)]
use crate::prepare::types::PreparedNode;
use crate::run::interface::RunServicePort;
use crate::test_streams::{equals, node, relation};
use crate::test_tables::Store;
use crate::test_tables::TestTable;
use crate::test_worker::Work;
use crate::{
    operands::types::Direction, operands::types::ExistsMark, operands::types::SelectItem,
    operands::types::SelectedColumns, operator_catalog::errors::NoColumnNamedFault,
    operator_catalog::errors::OperatorFault, operator_catalog::types::AxisArguments,
    operator_catalog::types::OperatorCall, prepare::types::PlanInput, test_streams, test_worker,
};
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_tree::tree_read::interface::TreeReadServicePort;

const SOURCE: &str =
    "crates/ryo/crates/operators/src/inbound/use_cases/run/use_case_test/axis_layout/test.rs";
type Step = (OperatorCall, Vec<PlanInput<'static>>);
fn named_endpoint(source: &str, child: &str) -> OperatorCall {
    let OperatorCall::Select(mut select) = test_streams::all_selected() else {
        panic!("expected select")
    };
    select.columns = SelectedColumns::Items(
        [
            ("parent", "parent"),
            ("child", child),
            ("ordinal", "ordinal"),
            ("field", "field"),
            ("file", "file"),
            ("id", source),
        ]
        .map(|(name, from)| SelectItem {
            name: name.to_owned().into(),
            value: test_streams::column(from),
        })
        .to_vec()
        .into(),
    );
    OperatorCall::Select(select)
}
fn axis(inputs: [u32; 3]) -> Step {
    (
        OperatorCall::Axis(AxisArguments {
            from: 0.into(),
            relation: 1.into(),
            domain: 2.into(),
            direction: Direction::Child,
            exists: ExistsMark::Unmarked,
        }),
        inputs.map(node).to_vec(),
    )
}
fn prepared(
    calls: &[Step],
) -> Work<
    impl TreeReadServicePort + use<>,
    impl InternServicePort + use<>,
    impl RunServicePort<Store> + use<>,
> {
    let fixture_words = crate::kernel_fixture::symbols(Off);
    let shape = Shape::from(
        [
            ("parent", CellKind::Node),
            ("child", CellKind::Node),
            ("ordinal", CellKind::Number),
            ("field", CellKind::Symbol),
            ("file", CellKind::File),
        ]
        .map(|(name, kind)| ShapeColumn {
            name: name.to_owned().into(),
            kind,
        })
        .to_vec(),
    );
    let mut dictionary = fixture_words.layer(&FrozenDictionary::default());
    let field = u64::from(u32::from(
        fixture_words.intern(&mut dictionary, b"f".as_slice().into()),
    ));
    let physical = [
        [1, 2, 0, field, 0],
        [1, 3, 0, field, 0],
        [2, 4, 0, field, 0],
        [3, 5, 0, field, 0],
    ];
    let data = TestTable::from_rows(&shape, &physical.each_ref().map(<[_; 5]>::as_slice));
    let graph = calls
        .iter()
        .map(|(call, inputs)| (call, inputs.as_slice()))
        .collect::<Vec<_>>();
    test_worker::using_dictionary(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &graph,
        &[shape],
        vec![data],
        Off,
        dictionary,
    )
    .unwrap()
}

#[test]
fn shared_inputs() {
    for (label, slots) in [
        (
            "an_axis_whose_domain_is_its_starts_answers_as_over_separate_nodes",
            [0, 1, 0],
        ),
        (
            "an_axis_whose_domain_is_its_edges_answers_as_over_separate_nodes",
            [0, 1, 1],
        ),
        (
            "an_axis_over_one_node_for_all_three_inputs_answers_as_over_separate_nodes",
            [0, 0, 0],
        ),
    ] {
        let make = |inputs| {
            prepared(&[
                (named_endpoint("parent", "child"), vec![relation()]),
                (named_endpoint("parent", "child"), vec![relation()]),
                (named_endpoint("parent", "child"), vec![relation()]),
                axis(inputs),
            ])
        };
        let mut shared = make(slots);
        let mut independent = make([0, 1, 2]);
        let actual = test_streams::output(&mut shared, 3).unwrap();
        assert_eq!(actual, test_streams::output(&mut independent, 3).unwrap());
        let endpoints = actual
            .into_iter()
            .map(|row| (row[0], row[1], row[6]))
            .collect::<Vec<_>>();
        crate::cases::check(
            SOURCE,
            label,
            &vec![(1, 2, 2), (1, 2, 3), (1, 3, 2), (1, 3, 3)],
            &endpoints,
        );
    }
    // Original positional binding assigned parent to the starts and child to domain admission.
    let mut original = prepared(&[
        (named_endpoint("parent", "child"), vec![relation()]),
        (test_streams::all_selected(), vec![relation()]),
        (named_endpoint("child", "child"), vec![relation()]),
        axis([0, 1, 2]),
    ]);
    let reached = test_streams::output(&mut original, 3)
        .unwrap()
        .into_iter()
        .map(|row| row[6])
        .collect::<Vec<_>>();
    assert_eq!(reached, [2, 3, 2, 3, 4, 5]);
}

fn empty_graph() -> Vec<Step> {
    vec![
        (equals("field", "absent"), vec![relation()]),
        (named_endpoint("parent", "child"), vec![node(0)]),
        (test_streams::all_selected(), vec![relation()]),
        (named_endpoint("child", "child"), vec![relation()]),
        axis([1, 2, 3]),
    ]
}
fn shape(
    work: &Work<impl TreeReadServicePort, impl InternServicePort, impl RunServicePort<Store>>,
    n: u32,
) -> Vec<CellKind> {
    PreparedNode::from((&work.plan, n.into()))
        .shape
        .as_ref()
        .iter()
        .map(|column| column.kind)
        .collect()
}
#[test]
fn empty_and_typed_outputs() {
    let mut calls = empty_graph();
    // The modern Axis appends its related id. Its consumer selects the requested columns.
    calls.push((
        test_streams::project(&["parent", "child", "ordinal", "field", "file", "related"]),
        vec![node(4)],
    ));
    calls.push((
        test_streams::join(
            "related",
            "child",
            &[("field", "l", "field"), ("ordinal", "r", "ordinal")],
        ),
        vec![node(4), node(3)],
    ));
    let mut worker = prepared(&calls);
    let mut expected_axis = shape(&worker, 1);
    expected_axis.push(CellKind::Node);
    assert_eq!(shape(&worker, 4), expected_axis);
    assert_eq!(test_streams::output(&mut worker, 5), Ok(vec![]));
    crate::cases::check(
        SOURCE,
        "an_axis_over_no_start_rows_answers_the_start_row_then_a_node",
        &vec![
            CellKind::Node,
            CellKind::Node,
            CellKind::Number,
            CellKind::Symbol,
            CellKind::File,
            CellKind::Node,
        ],
        &shape(&worker, 5),
    );
    assert_eq!(test_streams::output(&mut worker, 6), Ok(vec![]));
    crate::cases::check(
        SOURCE,
        "an_axis_over_no_start_rows_reads_its_right_output_kinds_from_the_domain",
        &vec![CellKind::Symbol, CellKind::Number],
        &shape(&worker, 6),
    );
    let mut symbol_child = prepared(&[
        (named_endpoint("parent", "child"), vec![relation()]),
        (named_endpoint("parent", "field"), vec![relation()]),
        (named_endpoint("child", "child"), vec![relation()]),
        axis([0, 1, 2]),
    ]);
    assert_eq!(shape(&symbol_child, 1)[1], CellKind::Symbol);
    assert_eq!(test_streams::output(&mut symbol_child, 3), Ok(vec![]));
    crate::cases::check(
        SOURCE,
        "an_axis_declares_its_reached_column_a_node",
        &Some(&CellKind::Node),
        &shape(&symbol_child, 3).last(),
    );
}

#[test]
fn missing_projections() {
    let mut start = empty_graph();
    start[1].0 = test_streams::all_selected();
    let mut domain = empty_graph();
    domain[3].0 = test_streams::all_selected();
    for (label, mut graph, malformed) in [
        (
            "an_axis_over_no_start_rows_refuses_a_start_column_past_its_rows",
            start,
            1_u32,
        ),
        (
            "an_axis_over_no_start_rows_refuses_an_output_column_past_the_domain",
            domain,
            3_u32,
        ),
    ] {
        let mut empty = prepared(&graph);
        assert_eq!(test_streams::output(&mut empty, 4), Ok(vec![]));
        assert_eq!(shape(&empty, 4).last(), Some(&CellKind::Node));
        graph[0].0 = test_streams::all_selected();
        let mut worker = prepared(&graph);
        let expected = OperatorFault::NoColumnNamed(Box::new(NoColumnNamedFault {
            name: "id".to_owned().into(),
            shape: PreparedNode::from((&worker.plan, malformed.into()))
                .shape
                .clone(),
        }));
        crate::cases::check(
            SOURCE,
            label,
            &Err(expected),
            &test_streams::output(&mut worker, 4),
        );
    }
    // Main accepted positional projections on Axis itself. The current plan puts them in source or consumer nodes.
    let mut bad_start = empty_graph();
    bad_start[1].0 = test_streams::project(&["missing99"]);
    let mut bad_domain = empty_graph();
    bad_domain.push((
        test_streams::join("related", "id", &[("id", "r", "id")]),
        vec![node(4), node(3)],
    ));
    bad_domain.push((test_streams::project(&["missing98"]), vec![node(5)]));
    for (graph, consumer, missing) in [
        (bad_start, 4_u32, "missing99"),
        (bad_domain, 6, "missing98"),
    ] {
        assert!(
            matches!(test_streams::output(&mut prepared(&graph),consumer), Err(OperatorFault::NoColumnNamed(detail)) if detail.name.as_ref()==missing)
        );
    }
}
