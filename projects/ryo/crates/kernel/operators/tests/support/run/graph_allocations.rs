//! Measure complete and seeded graph traversal with the same physical worker.
use super::{
    builder,
    row_allocations::{name, rounds, shape},
    tables::TestTable,
};
use instrumentation::Off;
use ryo_operators as ops;
use ryo_table::{
    stored_read::interface::StoredReadServicePort as _,
    table::{
        schema::Shape,
        types::{CellKind, ShapeColumn},
    },
};
pub(crate) fn graph() -> Vec<(&'static str, [u64; 2])> {
    let root_shape = shape(&["root", "state"]);
    let edge_shape = shape(&[
        "source",
        "destination",
        "ordinal",
        "edge",
        "before",
        "after",
    ]);
    let lattice_shape = shape(&["lo", "hi"]);
    let edges = TestTable::from_rows(&edge_shape, &[&[0, 1, 0, 10, 0, 1], &[1, 0, 1, 11, 1, 1]]);
    let roots = TestTable::from_rows(&root_shape, &[&[0, 0]]);
    let lattice = TestTable::from_rows(&lattice_shape, &[&[0, 0], &[0, 1], &[1, 1]]);
    let closure = ops::OperatorCall::Closure(ops::EdgeArguments {
        edges: 0.into(),
        source: name("source"),
        destination: name("destination"),
        keys: ops::EdgeKeys::Written(vec![]),
    });
    let cycles = ops::OperatorCall::Cycles(ops::CyclesArguments {
        edges: 0.into(),
        source: name("source"),
        destination: name("destination"),
    });
    let ordered = ops::OperatorCall::OrderedDfs(ops::OrderedDfsArguments {
        from: 0.into(),
        root: name("root"),
        edges: 1.into(),
        source: name("source"),
        destination: name("destination"),
        order: name("ordinal"),
        edge: name("edge"),
        keys: vec![],
        output: name("visit"),
    });
    let worklist = ops::OperatorCall::Worklist(ops::WorklistArguments {
        from: 0.into(),
        edges: 1.into(),
        lattice: 2.into(),
        root: name("root"),
        state: name("state"),
        source: name("source"),
        destination: name("destination"),
        order: name("ordinal"),
        before: name("before"),
        output: name("reached"),
        after: name("after"),
        lower: name("lo"),
        upper: name("hi"),
        root_keys: vec![],
        edge_keys: vec![],
        written_inputs: ops::StepInputs(vec![0.into(), 1.into(), 2.into()]),
    });
    vec![
        (
            "reach",
            rounds(
                &closure,
                std::slice::from_ref(&edge_shape),
                vec![edges.clone()],
                4,
            ),
        ),
        (
            "components",
            rounds(
                &cycles,
                std::slice::from_ref(&edge_shape),
                vec![edges.clone()],
                2,
            ),
        ),
        (
            "ordered-dfs",
            rounds(
                &ordered,
                &[root_shape.clone(), edge_shape.clone()],
                vec![roots.clone(), edges.clone()],
                2,
            ),
        ),
        (
            "worklist",
            rounds(
                &worklist,
                &[root_shape, edge_shape, lattice_shape],
                vec![roots, edges, lattice],
                2,
            ),
        ),
    ]
}
/// The original Defines/SemanticChild join binds the first nodes of chains 3 and 70.
fn chain_tables(chains: u32) -> ([Shape; 2], Vec<TestTable>) {
    let typed = |columns: &[(&str, CellKind)]| -> Shape {
        columns
            .iter()
            .map(|(column, kind)| ShapeColumn {
                name: name(column),
                kind: *kind,
            })
            .collect::<Vec<_>>()
            .into()
    };
    let roots = typed(&[
        ("root", CellKind::Node),
        ("name", CellKind::Symbol),
        ("kind", CellKind::Symbol),
        ("field", CellKind::Symbol),
        ("scope", CellKind::Node),
        ("file", CellKind::File),
        ("span", CellKind::Span),
    ]);
    let edges = typed(&[
        ("from", CellKind::Node),
        ("to", CellKind::Node),
        ("ordinal", CellKind::Number),
        ("field", CellKind::Symbol),
        ("file", CellKind::File),
    ]);
    let pairs = (0..u64::from(chains))
        .flat_map(|chain| (chain * 11..chain * 11 + 10).map(|at| [at, at + 1, 0, 0, 0]))
        .collect::<Vec<_>>();
    let edge_table = TestTable::from_rows(
        &edges,
        &pairs.iter().map(<[u64; 5]>::as_slice).collect::<Vec<_>>(),
    );
    let root_table = TestTable::from_rows(
        &roots,
        &[&[33, 0, 0, 0, 33, 0, 0], &[770, 0, 0, 0, 770, 0, 0]],
    );
    ([roots, edges], vec![root_table, edge_table])
}

pub(crate) fn seeded_closure(chains: u32, materialize: bool) -> u64 {
    let (shapes, tables) = chain_tables(chains);
    let (closure, select) = seeded_join();
    let mut work = builder::restore_graph(
        builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &[
            (&closure, &[ops::PlanInput::Relation(1.into())]),
            (
                &select,
                &[
                    ops::PlanInput::Relation(0.into()),
                    ops::PlanInput::Node(0.into()),
                ],
            ),
        ],
        &shapes,
        tables,
        Off,
    )
    .expect("admitted two-node graph");
    if materialize {
        ops::run::service::protect(&mut work.worker, &[0.into()]);
    }
    let expected = [33, 770]
        .into_iter()
        .flat_map(|origin| (1..=10).map(move |offset| vec![origin, origin + offset]))
        .collect::<Vec<_>>();
    let mut last = 0;
    for round in 0_u8..2 {
        let before = dhat::HeapStats::get();
        let result = builder::execute(&mut work).expect("seeded graph executes");
        let after = dhat::HeapStats::get();
        last = after.total_blocks - before.total_blocks;
        let ops::NodeTable::Materialized(output) = result else {
            panic!("missing seeded answers")
        };
        assert_eq!(
            output.rows_as_words(),
            expected,
            "the selected roots reach their ten successors in order"
        );
        match ops::run::service::table(&work.worker, 0.into()) {
            ops::NodeTable::Absent => {
                assert!(!materialize, "unprotected source need not be materialized");
            }
            ops::NodeTable::Materialized(all) => {
                assert!(materialize, "the complete graph is present when protected");
                assert_eq!(
                    usize::from(all.reader().rows()),
                    usize::try_from(chains).unwrap() * 55,
                    "each eleven-node chain has 55 pairs"
                );
            }
            ops::NodeTable::Empty => panic!("the test graph has edges"),
        }
        drop(output);
        ops::run::service::ended(&mut work.worker);
        if round == 1 {
            let after_end = dhat::HeapStats::get();
            assert_eq!(
                after_end.curr_bytes, before.curr_bytes,
                "warmed seeded graph round must not leak retained heap bytes"
            );
        }
    }
    last
}
/// A closure feeding a join on the two original bound roots.
fn seeded_join() -> (ops::OperatorCall, ops::OperatorCall) {
    let alias = |text: &str| ops::SourceAlias::Written(text.to_owned().into());
    let column = |source, field| {
        ops::PlanExpression::Column(ops::ExpressionColumn {
            alias: alias(source),
            column: name(field),
        })
    };
    let closure = ops::OperatorCall::Closure(ops::EdgeArguments {
        edges: 0.into(),
        source: name("from"),
        destination: name("to"),
        keys: ops::EdgeKeys::Unwritten,
    });
    let select = ops::OperatorCall::Select(ops::SelectArguments {
        sources: vec![
            ops::SelectSource {
                alias: alias("roots"),
                step: 0.into(),
            },
            ops::SelectSource {
                alias: alias("reach"),
                step: 1.into(),
            },
        ],
        columns: ops::SelectedColumns::Items(
            vec![
                ops::SelectItem {
                    name: name("root"),
                    value: column("roots", "root"),
                },
                ops::SelectItem {
                    name: name("reached"),
                    value: column("reach", "to"),
                },
            ]
            .into(),
        ),
        condition: ops::RowCondition::Tested(
            ops::PlanExpression::Compare(ops::RowComparison {
                comparator: ops::Comparator::Equal,
                left: Box::new(column("roots", "root")),
                right: Box::new(column("reach", "from")),
            })
            .into(),
        ),
        probe: ops::ProbeMark::Unmarked,
        count: ops::CountMark::Unmarked,
    });
    (closure, select)
}
