//! Verify physical graph reads through real file workers, including wide and reordered partition keys.
#![cfg(test)]
use crate::file_run::interface::FileSessionServicePort as _;
use crate::run::interface::RunServicePort as _;
use crate::test_tables::{PORTS, PortCall, TestTable};
use crate::test_worker::Inputs;
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use crate::{
    operands::types::EdgeKeys, operands::types::StepInputs,
    operator_catalog::errors::OperatorFault, operator_catalog::types::EdgeArguments,
    operator_catalog::types::OperatorCall, operator_catalog::types::WorklistArguments,
    prepare::types::PlanInput, run::types::NodeTable, test_worker,
};
use instrumentation::Off;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ColumnName, ShapeColumn};
use std::sync::Arc;

fn names(words: &[&str]) -> Vec<ColumnName> {
    words.iter().map(|name| (*name).to_owned().into()).collect()
}

fn source(columns: &[&str], rows: &[&[u64]]) -> (Shape, TestTable) {
    let shape: Shape = names(columns)
        .into_iter()
        .map(|name| ShapeColumn {
            name,
            kind: CellKind::Number,
        })
        .collect::<Vec<_>>()
        .into();
    let table = TestTable::from_rows(&shape, rows);
    (shape, table)
}

/// Each distinct physical source column is bound once per invocation on these schemas.
fn read(
    operation: &OperatorCall,
    sources_with_shapes: Vec<(Shape, TestTable)>,
) -> Result<Vec<Vec<u64>>, OperatorFault> {
    let (shapes, tables): (Vec<_>, Vec<_>) = sources_with_shapes.into_iter().unzip();
    let identities = tables
        .iter()
        .map(|table| {
            (
                Arc::as_ptr(table.as_ref()).addr(),
                usize::from(table.width()),
            )
        })
        .collect::<Vec<_>>();
    let sources = (0..u32::try_from(tables.len()).expect("fixture relation count"))
        .map(|index| PlanInput::Relation(index.into()));
    let work = test_worker::restore(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        operation,
        sources,
        &shapes,
        tables,
        Off,
    )?;
    let mut inputs = Inputs::<_, true>::from(work.input);
    let mut buffers = crate::test_dispatch::traced(&work.worker, Off);
    let mut context = work.context;
    let _prior = PORTS.replace(Some(Vec::new()));
    let status = buffers.file()(&mut inputs, &mut context).run(&work.plan, work.node);
    let trace = PORTS.take().expect("physical store observations");
    status?;
    for (address, width) in identities {
        assert!(!trace.contains(&PortCall::Cell(address)), "{trace:?}");
        let mut columns = trace
            .iter()
            .filter_map(|call| match call {
                PortCall::Column(table, column) if *table == address => Some(u32::from(*column)),
                PortCall::Column(..)
                | PortCall::Cell(_)
                | PortCall::Read(_)
                | PortCall::Release(_)
                | PortCall::Prepare => None,
            })
            .collect::<Vec<_>>();
        columns.sort_unstable();
        assert_eq!(
            columns,
            (0..u32::try_from(width).unwrap()).collect::<Vec<_>>()
        );
    }
    match buffers.table(work.node) {
        NodeTable::Materialized(table) => Ok(table.rows_as_words()),
        NodeTable::Empty => Ok(Vec::new()),
        NodeTable::Absent => Err(OperatorFault::NotRun),
    }
}

#[test]
fn partitioned_graphs_open_each_input_column_once() -> Result<(), OperatorFault> {
    let keys = names(&["c", "partition", "a", "d", "b"]);
    let args = EdgeArguments {
        edges: 0.into(),
        source: "from".to_owned().into(),
        destination: "to".to_owned().into(),
        keys: EdgeKeys::Written(keys),
    };
    let edges = source(
        &["from", "to", "a", "b", "c", "d", "partition"],
        &[
            &[1, 2, 7, 31, 42, 53, 10],
            &[2, 3, 7, 31, 42, 53, 10],
            &[3, 3, 7, 31, 42, 53, 10],
            &[1, 4, 7, 31, 42, 53, 20],
            &[4, 4, 7, 31, 42, 53, 20],
            &[1, 5, 8, 31, 42, 53, 10],
            &[5, 5, 8, 31, 42, 53, 10],
        ],
    );
    for (call, expected) in [
        (
            OperatorCall::Closure(args.clone()),
            vec![
                [7, 10, 1, 2],
                [7, 10, 1, 3],
                [7, 10, 2, 3],
                [7, 10, 3, 3],
                [7, 20, 1, 4],
                [7, 20, 4, 4],
                [8, 10, 1, 5],
                [8, 10, 5, 5],
            ],
        ),
        (
            OperatorCall::Follow(args),
            vec![
                [7, 10, 1, 3],
                [7, 10, 2, 3],
                [7, 10, 3, 3],
                [7, 20, 1, 4],
                [7, 20, 4, 4],
                [8, 10, 1, 5],
                [8, 10, 5, 5],
            ],
        ),
    ] {
        let empty = source(&["from", "to", "a", "b", "c", "d", "partition"], &[]);
        assert_eq!(read(&call, vec![empty])?, Vec::<Vec<u64>>::new());
        let actual = read(&call, vec![edges.clone()])?;
        let mut by_group = actual
            .iter()
            .map(|row| {
                let [42, partition, middle, 53, 31, from, to] = row.as_slice() else {
                    panic!("unexpected graph row {row:?}")
                };
                [*middle, *partition, *from, *to]
            })
            .collect::<Vec<_>>();
        by_group.sort_unstable();
        assert_eq!(by_group, expected);
    }
    Ok(())
}

#[test]
fn worklist_reads_reordered_partitions_through_bound_columns() -> Result<(), OperatorFault> {
    let name = |word: &str| ColumnName::from(word.to_owned());
    let call = OperatorCall::Worklist(WorklistArguments {
        from: 0.into(),
        edges: 1.into(),
        lattice: 2.into(),
        root: name("root"),
        state: name("state"),
        source: name("from"),
        destination: name("to"),
        order: name("rank"),
        before: name("before"),
        after: name("after"),
        output: name("reached"),
        lower: name("lo"),
        upper: name("hi"),
        root_keys: names(&["file", "part"]),
        edge_keys: names(&["owner", "group"]),
        written_inputs: StepInputs(vec![0.into(), 1.into(), 2.into()]),
    });
    let roots = source(
        &["root", "part", "state", "file"],
        &[&[1, 20, 0, 7], &[1, 10, 0, 7]],
    );
    let edges = source(
        &["to", "group", "rank", "before", "from", "owner", "after"],
        &[
            &[4, 20, 1, 0, 1, 7, 1],
            &[2, 10, 2, 0, 1, 7, 1],
            &[3, 10, 0, 1, 2, 7, 1],
        ],
    );
    let order = source(&["hi", "lo"], &[&[0, 0], &[1, 0], &[1, 1]]);
    let no_edges = source(
        &["to", "group", "rank", "before", "from", "owner", "after"],
        &[],
    );
    assert_eq!(
        read(&call, vec![roots.clone(), no_edges, order.clone()])?,
        Vec::<Vec<u64>>::new()
    );
    let result = read(&call, vec![roots, edges, order])?;
    assert_eq!(
        result,
        [
            [7, 10, 1, 1, 2, 2, 0, 1],
            [7, 10, 1, 2, 3, 0, 1, 1],
            [7, 20, 1, 1, 4, 1, 0, 1]
        ]
    );
    Ok(())
}

#[test]
fn aliased_graph_and_worklist_arguments_open_each_column_once() -> Result<(), OperatorFault> {
    let name = |word: &str| ColumnName::from(word.to_owned());
    let closure = OperatorCall::Closure(EdgeArguments {
        edges: 0.into(),
        source: name("from"),
        destination: name("to"),
        keys: EdgeKeys::Written(names(&["from"])),
    });
    let closure_edges = source(&["from", "to"], &[&[1, 2], &[1, 3]]);
    let mut closure_rows = read(&closure, vec![closure_edges])?;
    closure_rows.sort_unstable();
    assert_eq!(closure_rows, vec![vec![1, 1, 2], vec![1, 1, 3]]);

    let worklist = OperatorCall::Worklist(WorklistArguments {
        from: 0.into(),
        edges: 1.into(),
        lattice: 2.into(),
        root: name("root"),
        state: name("state"),
        source: name("from"),
        destination: name("to"),
        order: name("rank"),
        before: name("state"),
        after: name("state"),
        output: name("reached"),
        lower: name("point"),
        upper: name("point"),
        root_keys: names(&["root"]),
        edge_keys: names(&["from"]),
        written_inputs: StepInputs(vec![0.into(), 1.into(), 2.into()]),
    });
    let roots = source(&["root", "state"], &[&[1, 0]]);
    let edges = source(&["from", "to", "rank", "state"], &[&[1, 2, 0, 0]]);
    let order = source(&["point"], &[&[0]]);
    assert_eq!(
        read(&worklist, vec![roots, edges, order])?,
        vec![vec![1, 1, 1, 2, 0, 0, 0]]
    );
    Ok(())
}
