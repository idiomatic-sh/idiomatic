//! Run the archived graph operations over their actual input rows and field kinds.
#![cfg(test)]
use crate::file_run::interface::FileSessionServicePort as _;
use crate::run::interface::RunServicePort as _;
use crate::run::service_test::graphs::test;
use crate::test_observed::{Observed, Supply};
use crate::test_tables::TestTable;
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use crate::{
    cases, compare::types::Comparator, compare::types::PlanExpression,
    compare::types::RowComparison, operator_catalog::errors::NoColumnNamedFault,
    operator_catalog::errors::OperatorFault, operator_catalog::types::AntijoinArguments,
    operator_catalog::types::CyclesArguments, operator_catalog::types::OperatorCall,
    operator_catalog::types::OrderedDfsArguments, prepare::types::PlanInput, run::types::NodeTable,
    test_streams, test_worker,
};
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ColumnName, ShapeColumn};
use std::cell::{Cell, RefCell};

const ORIGIN: &str =
    "crates/ryo/crates/operators/src/inbound/use_cases/run/use_case_test/kinds/test.rs";
fn name(text: &str) -> ColumnName {
    text.to_owned().into()
}
fn schema() -> Shape {
    [
        ("parent", CellKind::Node),
        ("child", CellKind::Node),
        ("ordinal", CellKind::Number),
        ("field", CellKind::Symbol),
        ("file", CellKind::File),
    ]
    .map(|(n, kind)| ShapeColumn {
        name: name(n),
        kind,
    })
    .to_vec()
    .into()
}
fn table(rows: &[[u64; 3]]) -> TestTable {
    let physical: Vec<_> = rows
        .iter()
        .map(|&[parent, child, ordinal]| [parent, child, ordinal, 0, 0])
        .collect();
    TestTable::from_rows(
        &schema(),
        &physical
            .iter()
            .map(<[u64; 5]>::as_slice)
            .collect::<Vec<_>>(),
    )
}
fn walk(root: &str, source: &str, dest: &str, order: &str) -> OperatorCall {
    OperatorCall::OrderedDfs(OrderedDfsArguments {
        from: 0.into(),
        edges: 1.into(),
        root: name(root),
        source: name(source),
        destination: name(dest),
        order: name(order),
        edge: name("ordinal"),
        keys: vec![],
        output: name("visit"),
    })
}
fn execute(call: &OperatorCall, input: &[[u64; 3]]) -> Result<Vec<Vec<u64>>, OperatorFault> {
    let sources = if matches!(call, OperatorCall::Cycles(_)) {
        vec![PlanInput::Relation(0.into())]
    } else {
        vec![PlanInput::Relation(0.into()), PlanInput::Relation(0.into())]
    };
    let mut work = test_worker::restore(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        call,
        sources,
        &[schema()],
        vec![table(input)],
        Off,
    )?;
    published(test_worker::execute(&mut work)?)
}
fn published(rows: NodeTable<TestTable>) -> Result<Vec<Vec<u64>>, OperatorFault> {
    match rows {
        NodeTable::Materialized(table) => Ok(table.rows_as_words()),
        NodeTable::Empty => Ok(vec![]),
        NodeTable::Absent => Err(OperatorFault::NotRun),
    }
}
const WALKED: [[u64; 3]; 4] = [[1, 3, 2], [1, 2, 1], [2, 3, 0], [3, 1, 0]];

#[test]
fn succeeds() -> Result<(), OperatorFault> {
    let call = walk("parent", "parent", "child", "ordinal");
    let rows = execute(&call, &WALKED)?;
    let expected = [
        [1, 1, 2, 1, 0],
        [1, 2, 3, 0, 1],
        [1, 3, 1, 0, 2],
        [1, 1, 3, 2, 3],
        [2, 2, 3, 0, 0],
        [2, 3, 1, 0, 1],
        [2, 1, 2, 1, 2],
        [2, 1, 3, 2, 3],
        [3, 3, 1, 0, 0],
        [3, 1, 2, 1, 1],
        [3, 2, 3, 0, 2],
        [3, 1, 3, 2, 3],
    ];
    cases::check(
        ORIGIN,
        "an_ordered_walk_follows_the_order_column",
        &expected.map(Vec::from).to_vec(),
        &rows,
    );
    let cycle = OperatorCall::Cycles(CyclesArguments {
        edges: 0.into(),
        source: name("parent"),
        destination: name("child"),
    });
    let graph = [
        [1, 2, 0],
        [2, 1, 0],
        [3, 3, 0],
        [4, 5, 0],
        [5, 6, 0],
        [9, 7, 0],
        [7, 8, 0],
        [8, 9, 0],
        [9, 10, 0],
    ];
    cases::check(
        ORIGIN,
        "cycles_are_marked_by_tarjan",
        &[1, 2, 3, 7, 8, 9].map(|n| vec![n, n]).to_vec(),
        &execute(&cycle, &graph)?,
    );
    cases::check(
        ORIGIN,
        "a_second_ordered_walk_numbers_texts_as_the_first_interned_them",
        &vec![9, 7],
        &two_walks()?,
    );
    cases::check(
        ORIGIN,
        "an_antijoin_of_a_later_row_keeps_each_partition_s_extremum",
        &[
            [1, 3, 2],
            [1, 4, 2],
            [6, 7, 5],
            [8, 11, 4],
            [1, 2, 0],
            [6, 7, 5],
            [8, 9, 3],
            [8, 10, 3],
        ]
        .map(Vec::from)
        .to_vec(),
        &extrema()?,
    );
    Ok(())
}
#[test]
fn refuses() {
    let call = walk("parent", "parent", "child", "ordinal");
    cases::check(
        ORIGIN,
        "an_ordered_walk_over_two_edges_of_one_source_of_equal_order_is_refused",
        &Err(OperatorFault::DuplicateDfsOrder),
        &execute(&call, &[[1, 2, 0], [1, 3, 0]]),
    );
    let missing = walk("absent", "parent", "child", "ordinal");
    cases::check(
        ORIGIN,
        "a_root_row_without_its_root_column_is_refused",
        &Err(OperatorFault::NoColumnNamed(Box::new(NoColumnNamedFault {
            name: name("absent"),
            shape: schema(),
        }))),
        &execute(&missing, &WALKED),
    );
    let text = walk("parent", "parent", "child", "field");
    cases::check(
        ORIGIN,
        "an_ordered_walk_over_an_order_that_is_not_a_number_is_refused",
        &Err(OperatorFault::DuplicateDfsOrder),
        &execute(&text, &WALKED),
    );
}
fn two_walks() -> Result<Vec<u64>, OperatorFault> {
    let fixture_words = crate::kernel_fixture::symbols(Off);
    let mut dict = fixture_words.layer(&FrozenDictionary::default());
    let [string, integer] = ["string", "integer"].map(|word| {
        u64::from(u32::from(
            fixture_words.intern(&mut dict, word.as_bytes().into()),
        ))
    });
    let shape = schema();
    let graph = TestTable::from_rows(&shape, &[&[1, 1, 7, string, 0], &[2, 2, 9, integer, 0]]);
    let roots = TestTable::from_rows(&shape, &[&[1, 1, 0, integer, 0], &[1, 1, 0, string, 0]]);
    let first = walk("field", "field", "field", "ordinal");
    let mut work = test_worker::using_dictionary(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[
            (
                &first,
                &[PlanInput::Relation(0.into()), PlanInput::Relation(0.into())],
            ),
            (
                &first,
                &[PlanInput::Relation(1.into()), PlanInput::Relation(0.into())],
            ),
        ],
        &[shape.clone(), shape],
        vec![graph, roots],
        Off,
        dict,
    )?;
    let edge_order = |rows: NodeTable<TestTable>| -> Result<Vec<u64>, OperatorFault> {
        published(rows)?
            .iter()
            .map(|row| row.get(3).copied().ok_or(OperatorFault::ShapeMismatch))
            .collect()
    };
    assert_eq!(
        edge_order(test_worker::at(&mut work, 0.into())?)?,
        vec![7, 9]
    );
    edge_order(test_worker::at(&mut work, 1.into())?)
}
fn extrema() -> Result<Vec<Vec<u64>>, OperatorFault> {
    let input = [
        [1, 2, 0],
        [1, 3, 2],
        [1, 4, 2],
        [1, 5, 1],
        [6, 7, 5],
        [8, 9, 3],
        [8, 10, 3],
        [8, 11, 4],
    ];
    let join = test_streams::join(
        "parent",
        "parent",
        &[
            ("parent", "l", "parent"),
            ("child", "l", "child"),
            ("ordinal", "l", "ordinal"),
            ("other", "r", "ordinal"),
        ],
    );
    let project = test_streams::project(&["parent", "child", "ordinal"]);
    let keys = ["parent", "child", "ordinal"].map(name).to_vec();
    let anti = OperatorCall::Antijoin(AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: keys.clone(),
        right_on: keys,
    });
    let base = PlanInput::Relation(0.into());
    let mut all = vec![];
    for comparator in [Comparator::Less, Comparator::Greater] {
        let select = test_streams::select(PlanExpression::Compare(RowComparison {
            comparator,
            left: Box::new(test_streams::column("ordinal")),
            right: Box::new(test_streams::column("other")),
        }));
        let mut work = test_worker::restore_graph(
            crate::run_factory::empty_tree(),
            crate::kernel_fixture::symbols(Off),
            &[
                (&join, &[base, base]),
                (&select, &[test_streams::node(0)]),
                (&project, &[test_streams::node(1)]),
                (&anti, &[base, test_streams::node(2)]),
            ],
            &[schema()],
            vec![table(&input)],
            Off,
        )?;
        for row in published(test_worker::execute(&mut work)?)? {
            all.push(row.get(..3).ok_or(OperatorFault::ShapeMismatch)?.to_vec());
        }
    }
    Ok(all)
}

/// Choosing seeded reach must preserve the first failing input. An empty driver
/// needs no edge table, independently of whether the whole reach is retained.
#[test]
fn closure_join_drives_before_asking_for_edges() -> Result<(), OperatorFault> {
    for protect in [false, true] {
        let mut run = test::joined(&[[1, 2, 0]], &[[1, 0, 0]], false, protect)?;
        let malformed = TestTable::from_rows(&crate::test_dispatch::numeric_shape(1), &[&[1]]);
        run.input.tables[1] = malformed;
        let mut provider = Observed {
            input: &mut run.input,
            reads: RefCell::default(),
            fills: Vec::new(),
            supply: Supply::Refuse(0.into()),
            external: Cell::default(),
        };
        let ask = run.worker.file()(&mut provider, &mut run.context).run(&run.plan, run.node);
        assert_eq!(ask, Err(OperatorFault::NotRun), "protected={protect}");
        assert_eq!(provider.fills, [0], "did not ask for malformed edges");
        provider.input.tables[0] = TestTable::from_rows(&test::shape(), &[]);
        provider.supply = Supply::All;
        run.worker.file()(&mut provider, &mut run.context).run(&run.plan, run.node)?;
        assert!(matches!(run.worker.table(run.node), NodeTable::Empty));
        assert_eq!(provider.fills, [0], "empty driver touched edges");
    }
    Ok(())
}
