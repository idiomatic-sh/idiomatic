//! The original cyclic edge graph, repeated starts, duplicate links, and unreachable component.
#![cfg(test)]
use crate::prepare::types::PreparedNode;
use crate::test_tables::TestTable;
use crate::{
    operands::types::Direction, operands::types::ExistsMark, operands::types::SelectItem,
    operands::types::SelectedColumns, operator_catalog::errors::OperatorFault,
    operator_catalog::types::AxisArguments, operator_catalog::types::OperatorCall,
    prepare::types::PlanInput, prepare::types::TreeForm, prepare::types::TreeInput,
    run::types::NativeExtent, run::types::NodeTable, test_streams, test_worker,
};
use CellKind::{File, Node};
use instrumentation::Off;
use ryo_relations::catalog::types::Relation;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use ryo_tree::tree_events::interface::TreeEventsServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort as _;

#[derive(Clone, Copy)]
enum Edges {
    Hosted,
    Stored,
    Projected,
}
fn shape(fields: &[(&str, CellKind)]) -> Shape {
    fields
        .iter()
        .map(|&(field, kind)| ShapeColumn {
            name: field.to_owned().into(),
            kind,
        })
        .collect::<Vec<_>>()
        .into()
}
fn graph(source: Edges, dir: Direction) -> Result<Vec<Vec<u64>>, OperatorFault> {
    let id = shape(&[("id", Node)]);
    let ends = shape(&[("parent", Node), ("child", Node)]);
    let stored = shape(&[("file", File), ("parent", Node), ("child", Node)]);
    let edges = [[1, 9], [1, 2], [1, 9], [9, 4], [2, 4], [4, 1], [90, 91]];
    let columns = edges.map(|[parent, child]| [0, parent, child]);
    let stored_table = TestTable::from_rows(&stored, &columns.each_ref().map(<[_; 3]>::as_slice));
    let from = TestTable::from_rows(&id, &[&[1], &[1], &[4], &[999]]);
    let domain = TestTable::from_rows(&id, &[&[1], &[2], &[9], &[9], &[4], &[91]]);
    let hosted = TestTable::from_rows(&ends, &edges.each_ref().map(<[_; 2]>::as_slice));
    let axis = OperatorCall::Axis(AxisArguments {
        from: 0.into(),
        relation: 1.into(),
        domain: 2.into(),
        direction: dir,
        exists: ExistsMark::Unmarked,
    });
    let OperatorCall::Select(mut select) = test_streams::all_selected() else {
        panic!("expected select")
    };
    select.columns = SelectedColumns::Items(
        [("child", "child"), ("parent", "parent"), ("again", "child")]
            .map(|(name, col)| SelectItem {
                name: name.to_owned().into(),
                value: test_streams::column(col),
            })
            .to_vec()
            .into(),
    );
    let selected = OperatorCall::Select(select);
    let tree_edges = match source {
        Edges::Hosted => PlanInput::Hosted(2.into()),
        Edges::Stored => PlanInput::Relation(2.into()),
        Edges::Projected => PlanInput::Node(0.into()),
    };
    let sources = [
        PlanInput::Hosted(0.into()),
        tree_edges,
        PlanInput::Hosted(1.into()),
    ];
    let relation = [PlanInput::Relation(2.into())];
    let mut steps = Vec::new();
    if matches!(source, Edges::Projected) {
        steps.push((&selected, relation.as_slice()));
    }
    steps.push((&axis, sources.as_slice()));
    let target = u32::try_from(steps.len() - 1).unwrap();
    let source_shape = if matches!(source, Edges::Hosted) {
        ends
    } else {
        stored
    };
    let mut work = test_worker::restore_graph(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &steps,
        &[id.clone(), id, source_shape],
        vec![from.clone(), domain.clone(), stored_table],
        Off,
    )?;
    work.input.hosted = vec![from, domain, hosted];
    test_streams::output(&mut work, target)
}
#[test]
fn physical_axes() -> Result<(), OperatorFault> {
    // Build 139 finish.rs:3165 looks up each child row once per start,
    // even when the same edge occurs twice. The three storage paths must agree.
    let dirs = [
        Direction::Parent,
        Direction::Child,
        Direction::Ancestor,
        Direction::Descendant,
        Direction::NearestAncestor,
    ];
    let mut counts = Vec::new();
    for dir in dirs {
        let rows = graph(Edges::Hosted, dir)?;
        assert_eq!(graph(Edges::Stored, dir)?, rows);
        assert_eq!(graph(Edges::Projected, dir)?, rows);
        counts.push(rows.len());
    }
    crate::cases::check(
        "crates/ryo/crates/execution/src/inbound/use_cases/execution/use_case_test/axis_graph/test.rs",
        "compact_axes_equal_ordinary_bfs_and_direct_bags_across_rules",
        &vec![4, 5, 12, 12, 3],
        &counts,
    );
    Ok(())
}

/// The immutable projection ordinals of Elements are id, kind, text, file and span.
fn native_elements(relation: u32, cols: &[ColumnNumber]) -> PlanInput<'_> {
    PlanInput::Tree(TreeInput {
        relation: relation.into(),
        catalog: Relation::SyntaxTree,
        slot: 0.into(),
        form: TreeForm::Elements,
        columns: cols,
    })
}
fn selected_root(kind: &str) -> OperatorCall {
    let OperatorCall::Select(mut select) = test_streams::equals("kind", kind) else {
        panic!("expected select")
    };
    select.columns = SelectedColumns::Items(
        vec![SelectItem {
            name: "id".to_owned().into(),
            value: test_streams::column("id"),
        }]
        .into(),
    );
    OperatorCall::Select(select)
}
#[derive(Clone, Copy)]
enum Traversal {
    Axis,
    Join,
}
fn published(mode: Traversal, root: &str) -> Result<(Vec<CellKind>, Vec<Vec<u64>>), OperatorFault> {
    let fixture_words = crate::kernel_fixture::symbols(Off);
    let elements = shape(&[
        ("id", Node),
        ("kind", CellKind::Symbol),
        ("text", CellKind::Symbol),
        ("file", File),
        ("span", CellKind::Span),
    ]);
    let edges = shape(&[("parent", Node), ("child", Node)]);
    let edge_columns = [0.into(), 1.into()];
    let tree_edges = PlanInput::Tree(TreeInput {
        relation: 0.into(),
        catalog: Relation::SyntaxChild,
        slot: 0.into(),
        form: TreeForm::Edges,
        columns: &edge_columns,
    });
    let first = selected_root(root);
    let axis = OperatorCall::Axis(AxisArguments {
        from: 0.into(),
        relation: 1.into(),
        domain: 2.into(),
        direction: Direction::Descendant,
        exists: ExistsMark::Unmarked,
    });
    let projection = test_streams::join(
        "related",
        "id",
        &[
            ("kind", "r", "kind"),
            ("start", "l", "id"),
            ("again", "r", "kind"),
        ],
    );
    let joined = test_streams::join("id", "id", &[("native", "r", "id"), ("start", "l", "id")]);
    let source = [native_elements(1, &[])];
    let axis_inputs = [test_streams::node(0), tree_edges, native_elements(1, &[])];
    let last_inputs = [test_streams::node(1), native_elements(1, &[])];
    let by_kind = shape(&[("kind", CellKind::Symbol), ("id", Node)]);
    let kind_id = [1.into(), 0.into()];
    let join_inputs = [test_streams::node(0), native_elements(2, &kind_id)];
    let mut steps = vec![(&first, source.as_slice())];
    match mode {
        Traversal::Axis => {
            steps.push((&axis, axis_inputs.as_slice()));
            steps.push((&projection, last_inputs.as_slice()));
        }
        Traversal::Join => steps.push((&joined, join_inputs.as_slice())),
    }
    let mut words = fixture_words.layer(&FrozenDictionary::default());
    let kinds = ["", "root", "token"].map(|spelling| {
        u64::from(u32::from(
            fixture_words.intern(&mut words, spelling.as_bytes().into()),
        ))
        .into()
    });
    let mut worker = test_worker::using_dictionary(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &steps,
        &[edges, elements, by_kind],
        vec![],
        Off,
        words,
    )?;
    let writer = worker.input.tree.writer(1.into());
    writer.enter_node(1.into(), 0.into(), 0.into());
    writer.token(2.into(), 0.into(), 0.into(), 1.into());
    writer.leave_node(1.into());
    let _finished = writer.finished();
    worker.context.bytes = b"x".to_vec();
    worker.input.extent = NativeExtent::Whole;
    worker.input.grammar_kinds = TestTable::vocabulary(kinds.iter().copied());
    worker.input.text_policy = vec![
        crate::run::types::TextCarriage::Omitted,
        crate::run::types::TextCarriage::Omitted,
        crate::run::types::TextCarriage::Carries,
    ];
    let output = PreparedNode::from((&worker.plan, worker.node)).shape;
    let schema = output
        .as_ref()
        .iter()
        .map(|col| col.kind)
        .collect::<Vec<_>>();
    match test_worker::execute(&mut worker)? {
        NodeTable::Absent => Err(OperatorFault::NotRun),
        NodeTable::Empty => Ok((schema, vec![])),
        NodeTable::Materialized(table) => {
            let view = worker.worker.as_ref().read(&table);
            let actual = (0..u32::try_from(usize::from(view.width())).unwrap())
                .map(|i| view.kind(i.into()))
                .collect::<Vec<_>>();
            assert_eq!(schema, actual);
            Ok((schema, table.rows_as_words()))
        }
    }
}
#[test]
fn traversal_schema_succeeds() -> Result<(), OperatorFault> {
    for (mode, label, expected) in [
        (
            Traversal::Axis,
            "native_axis_projection_matches_execution",
            vec![CellKind::Symbol, Node, CellKind::Symbol],
        ),
        (
            Traversal::Join,
            "native_join_view_matches_execution",
            vec![Node, Node],
        ),
    ] {
        let (from_root, results) = published(mode, "root")?;
        let (from_nothing, nothing) = published(mode, "absent")?;
        let expected_rows = match mode {
            Traversal::Axis => vec![vec![2, 0, 2]],
            Traversal::Join => vec![vec![0, 0]],
        };
        assert_eq!(results, expected_rows);
        crate::cases::check(
            "crates/ryo/crates/execution/src/inbound/use_cases/execution/use_case_test/traversal_schema/test.rs",
            label,
            &(expected.clone(), 1_usize, expected, 0_usize),
            &(from_root, results.len(), from_nothing, nothing.len()),
        );
    }
    Ok(())
}

#[test]
fn domain_axis_service_test_succeeds() -> Result<(), OperatorFault> {
    // Physically permuted duplicate endpoints are bound by their declared names.
    let rows = graph(Edges::Projected, Direction::Ancestor)?;
    let mut from_one = rows
        .iter()
        .filter(|row| row[0] == 1)
        .map(|row| row[1])
        .collect::<Vec<_>>();
    from_one.sort_unstable();
    crate::cases::check(
        "crates/ryo/crates/operators/src/domain/axis/service_test.rs",
        "an_axis_walks_its_columns_in_its_direction",
        &vec![1, 1, 2, 2, 4, 4, 9, 9],
        &from_one,
    );
    Ok(())
}
