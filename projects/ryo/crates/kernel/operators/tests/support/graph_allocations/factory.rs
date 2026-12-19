//! Measure complete and seeded graph traversal with the same physical worker.
use super::row_allocations::rounds;
use super::tables::TestTable;
use super::{row_allocations, run_factory};
use dhat::HeapStats;
use instrumentation::Off;
use ryo_operators as ops;
use ryo_operators::worker_frame::interface::WorkerFrameServicePort as _;
use ryo_operators::{
    compare::types::Comparator, compare::types::ExpressionColumn, compare::types::PlanExpression,
    compare::types::RowComparison, compare::types::SourceAlias, operands::types::CountMark,
    operands::types::EdgeKeys, operands::types::ProbeMark, operands::types::RowCondition,
    operands::types::SelectedColumns, operands::types::StepInputs,
    operator_catalog::types::CyclesArguments, operator_catalog::types::EdgeArguments,
    operator_catalog::types::OperatorCall, operator_catalog::types::OrderedDfsArguments,
    operator_catalog::types::SelectArguments, operator_catalog::types::WorklistArguments,
    prepare::types::PlanInput, run::types::NodeTable,
};
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};

pub(crate) fn graph() -> Vec<(&'static str, [u64; 2])> {
    let root_shape = row_allocations::shape(&["root", "state"]);
    let edge_shape = row_allocations::shape(&[
        "source",
        "destination",
        "ordinal",
        "edge",
        "before",
        "after",
    ]);
    let lattice_shape = row_allocations::shape(&["lo", "hi"]);
    let edges = TestTable::from_rows(&edge_shape, &[&[0, 1, 0, 10, 0, 1], &[1, 0, 1, 11, 1, 1]]);
    let roots = TestTable::from_rows(&root_shape, &[&[0, 0]]);
    let lattice = TestTable::from_rows(&lattice_shape, &[&[0, 0], &[0, 1], &[1, 1]]);
    let closure = OperatorCall::Closure(EdgeArguments {
        edges: 0.into(),
        source: row_allocations::name("source"),
        destination: row_allocations::name("destination"),
        keys: EdgeKeys::Written(vec![]),
    });
    let cycles = OperatorCall::Cycles(CyclesArguments {
        edges: 0.into(),
        source: row_allocations::name("source"),
        destination: row_allocations::name("destination"),
    });
    let ordered = OperatorCall::OrderedDfs(OrderedDfsArguments {
        from: 0.into(),
        root: row_allocations::name("root"),
        edges: 1.into(),
        source: row_allocations::name("source"),
        destination: row_allocations::name("destination"),
        order: row_allocations::name("ordinal"),
        edge: row_allocations::name("edge"),
        keys: vec![],
        output: row_allocations::name("visit"),
    });
    let worklist = OperatorCall::Worklist(WorklistArguments {
        from: 0.into(),
        edges: 1.into(),
        lattice: 2.into(),
        root: row_allocations::name("root"),
        state: row_allocations::name("state"),
        source: row_allocations::name("source"),
        destination: row_allocations::name("destination"),
        order: row_allocations::name("ordinal"),
        before: row_allocations::name("before"),
        output: row_allocations::name("reached"),
        after: row_allocations::name("after"),
        lower: row_allocations::name("lo"),
        upper: row_allocations::name("hi"),
        root_keys: vec![],
        edge_keys: vec![],
        written_inputs: StepInputs(vec![0.into(), 1.into(), 2.into()]),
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
                name: row_allocations::name(column),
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

/// Allocation totals observed during cold and warmed seeded-closure execution rounds.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ClosureAllocations {
    /// Total heap bytes allocated during the cold (`round == 0`) execution.
    pub(crate) cold_bytes: u64,
    /// Total heap allocation calls during the warmed (`round == 1`) execution.
    pub(crate) warm_blocks: u64,
    /// Total heap bytes allocated during the warmed (`round == 1`) execution.
    pub(crate) warm_bytes: u64,
}

pub(crate) fn seeded_closure(chains: u32, materialize: bool) -> ClosureAllocations {
    let (shapes, tables) = chain_tables(chains);
    let (closure, select) = seeded_join();
    let mut work = run_factory::restore_graph(
        run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[
            (&closure, &[PlanInput::Relation(1.into())]),
            (
                &select,
                &[PlanInput::Relation(0.into()), PlanInput::Node(0.into())],
            ),
        ],
        &shapes,
        tables,
        Off,
    )
    .expect("admitted two-node graph");
    if materialize {
        work.worker.protect(&[0.into()]);
    }
    let expected = [33, 770]
        .into_iter()
        .flat_map(|origin| (1..=10).map(move |offset| vec![origin, origin + offset]))
        .collect::<Vec<_>>();
    let mut last = ClosureAllocations {
        cold_bytes: 0,
        warm_blocks: 0,
        warm_bytes: 0,
    };
    for round in 0_u8..2 {
        let before = HeapStats::get();
        let result = run_factory::execute(&mut work).expect("seeded graph executes");
        let after = HeapStats::get();
        if round == 0 {
            last.cold_bytes = after.total_bytes - before.total_bytes;
        } else {
            last.warm_blocks = after.total_blocks - before.total_blocks;
            last.warm_bytes = after.total_bytes - before.total_bytes;
        }
        let NodeTable::Materialized(output) = result else {
            panic!("missing seeded answers")
        };
        assert_eq!(
            output.rows_as_words(),
            expected,
            "the selected roots reach their ten successors in order"
        );
        match work.worker.table(0.into()) {
            NodeTable::Absent => {
                assert!(!materialize, "unprotected source need not be materialized");
            }
            NodeTable::Materialized(all) => {
                assert!(materialize, "the complete graph is present when protected");
                assert_eq!(
                    usize::from(all.reader().rows()),
                    usize::try_from(chains).unwrap() * 55,
                    "each eleven-node chain has 55 pairs"
                );
            }
            NodeTable::Empty => panic!("the test graph has edges"),
        }
        drop(output);
        work.worker.ended();
        if round == 1 {
            let after_end = HeapStats::get();
            assert_eq!(
                after_end.curr_bytes, before.curr_bytes,
                "warmed seeded graph round must not leak retained heap bytes"
            );
        }
    }
    last
}
/// A closure feeding a join on the two original bound roots.
fn seeded_join() -> (OperatorCall, OperatorCall) {
    let alias = |text: &str| SourceAlias::Written(text.to_owned().into());
    let column = |source, field| {
        PlanExpression::Column(ExpressionColumn {
            alias: alias(source),
            column: row_allocations::name(field),
        })
    };
    let closure = OperatorCall::Closure(EdgeArguments {
        edges: 0.into(),
        source: row_allocations::name("from"),
        destination: row_allocations::name("to"),
        keys: EdgeKeys::Unwritten,
    });
    let select = OperatorCall::Select(SelectArguments {
        sources: vec![
            ops::operands::types::SelectSource {
                alias: alias("roots"),
                step: 0.into(),
            },
            ops::operands::types::SelectSource {
                alias: alias("reach"),
                step: 1.into(),
            },
        ],
        columns: SelectedColumns::Items(
            vec![
                ops::operands::types::SelectItem {
                    name: row_allocations::name("root"),
                    value: column("roots", "root"),
                },
                ops::operands::types::SelectItem {
                    name: row_allocations::name("reached"),
                    value: column("reach", "to"),
                },
            ]
            .into(),
        ),
        condition: RowCondition::Tested(
            PlanExpression::Compare(RowComparison {
                comparator: Comparator::Equal,
                left: Box::new(column("roots", "root")),
                right: Box::new(column("reach", "from")),
            })
            .into(),
        ),
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    });
    (closure, select)
}
