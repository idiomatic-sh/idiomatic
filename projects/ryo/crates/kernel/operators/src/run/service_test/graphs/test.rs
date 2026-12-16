//! Closure walks over cyclic, partitioned and independently seeded graphs.
#![cfg(test)]
use crate::file_run::{factory as file_run, interface::FileRunServicePort as _};
use crate::run::interface::RunServicePort;
use crate::test_observed::{Observed, Supply};
use crate::test_tables::Store;
use crate::test_tables::TestTable;
use crate::test_worker::Work;
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use crate::{
    compare::types::Comparator, compare::types::ExpressionColumn, compare::types::ExpressionPair,
    compare::types::Function, compare::types::FunctionCall, compare::types::PlanExpression,
    compare::types::RowComparison, compare::types::SourceAlias, operands::types::CountMark,
    operands::types::EdgeKeys, operands::types::ProbeMark, operands::types::RowCondition,
    operands::types::SelectItem, operands::types::SelectSource, operands::types::SelectedColumns,
    operator_catalog::errors::OperatorFault, operator_catalog::types::EdgeArguments,
    operator_catalog::types::OperatorCall, operator_catalog::types::SelectArguments,
    prepare::types::PlanInput, run::types::NodeTable, test_worker,
};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ColumnName, ShapeColumn};
use ryo_tree::tree_read::interface::TreeReadServicePort;
use std::cell::{Cell, RefCell};

const ORIGINAL: &str =
    "crates/ryo/crates/operators/src/inbound/use_cases/run/use_case_test/graphs/test.rs";

fn name(value: &str) -> ColumnName {
    value.to_owned().into()
}
pub(in crate::run::service_test) fn shape() -> Shape {
    [
        ("parent", CellKind::Node),
        ("child", CellKind::Node),
        ("ordinal", CellKind::Number),
    ]
    .map(|(field, kind)| ShapeColumn {
        name: name(field),
        kind,
    })
    .to_vec()
    .into()
}
fn closure(partitioned: bool) -> OperatorCall {
    OperatorCall::Closure(EdgeArguments {
        edges: 0.into(),
        source: name("parent"),
        destination: name("child"),
        keys: if partitioned {
            EdgeKeys::Written(vec![name("ordinal")])
        } else {
            EdgeKeys::Unwritten
        },
    })
}
fn table(shape: &Shape, edges: &[[u64; 3]]) -> TestTable {
    TestTable::from_rows(
        shape,
        &edges.iter().map(<[u64; 3]>::as_slice).collect::<Vec<_>>(),
    )
}
fn output(
    work: &mut Work<impl TreeReadServicePort, impl InternServicePort, impl RunServicePort<Store>>,
) -> Result<Vec<Vec<u64>>, OperatorFault> {
    match test_worker::execute(work)? {
        NodeTable::Materialized(table) => Ok(table.rows_as_words()),
        NodeTable::Empty => Ok(vec![]),
        NodeTable::Absent => Err(OperatorFault::NotRun),
    }
}

pub(in crate::run::service_test) fn complete(
    edges: &[[u64; 3]],
    partitioned: bool,
) -> Result<Vec<Vec<u64>>, OperatorFault> {
    let schema = shape();
    let mut work = test_worker::restore(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &closure(partitioned),
        [PlanInput::Relation(0.into())],
        std::slice::from_ref(&schema),
        vec![table(&schema, edges)],
        Off,
    )?;
    output(&mut work)
}

pub(in crate::run::service_test) fn self_match(field: &str) -> OperatorCall {
    crate::test_streams::select(PlanExpression::Call(FunctionCall {
        function: Function::Matches,
        arguments: vec![
            crate::test_streams::column(field),
            crate::test_streams::column(field),
        ],
    }))
}
fn alias(text: &str) -> SourceAlias {
    SourceAlias::Written(text.to_owned().into())
}
fn column(source: &str, field: &str) -> PlanExpression {
    PlanExpression::Column(ExpressionColumn {
        alias: alias(source),
        column: name(field),
    })
}
fn same(left_key: &str, right_key: &str) -> PlanExpression {
    PlanExpression::Compare(RowComparison {
        comparator: Comparator::Equal,
        left: Box::new(column("left", left_key)),
        right: Box::new(column("reach", right_key)),
    })
}
fn join(left_key: &str, residual: bool) -> OperatorCall {
    let condition = if residual {
        PlanExpression::And(ExpressionPair {
            left: Box::new(same(left_key, "parent")),
            right: Box::new(same("child", "child")),
        })
    } else {
        same(left_key, "parent")
    };
    OperatorCall::Select(SelectArguments {
        sources: vec![
            SelectSource {
                alias: alias("left"),
                step: 0.into(),
            },
            SelectSource {
                alias: alias("reach"),
                step: 1.into(),
            },
        ],
        columns: SelectedColumns::Items(
            vec![
                SelectItem {
                    name: name("from"),
                    value: column("left", left_key),
                },
                SelectItem {
                    name: name("to"),
                    value: column("reach", "child"),
                },
            ]
            .into(),
        ),
        condition: RowCondition::Tested(condition.into()),
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    })
}
pub(in crate::run::service_test) fn joined(
    edges: &[[u64; 3]],
    seeds: &[[u64; 3]],
    residual: bool,
    protect: bool,
) -> Result<
    Work<
        impl TreeReadServicePort + use<>,
        impl InternServicePort + use<>,
        impl RunServicePort<Store> + use<>,
    >,
    OperatorFault,
> {
    let schema = shape();
    let mut work = test_worker::restore_graph(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &[
            (&closure(false), &[PlanInput::Relation(1.into())]),
            (
                &join("parent", residual),
                &[PlanInput::Relation(0.into()), PlanInput::Node(0.into())],
            ),
        ],
        &[schema.clone(), schema.clone()],
        vec![table(&schema, seeds), table(&schema, edges)],
        Off,
    )?;
    if protect {
        work.worker.protect(&[0.into()]);
    }
    Ok(work)
}
pub(in crate::run::service_test) fn chains(count: u32, length: u32) -> Vec<[u64; 3]> {
    (0..u64::from(count))
        .flat_map(|chain| {
            let first = chain * (u64::from(length) + 1);
            (first..first + u64::from(length)).map(|start| [start, start + 1, 0])
        })
        .collect()
}
#[test]
fn succeeds() -> Result<(), OperatorFault> {
    check_graph_fault_order()?;
    let mut edges = vec![
        [3, 1, 0],
        [1, 2, 0],
        [2, 3, 0],
        [1, 4, 1],
        [5, 1, 0],
        [1, 2, 2],
    ];
    let mut reached = complete(&edges, false)?;
    // The 139 operator preserves per-origin DFS order. The older case compared sorted sets.
    reached.sort();
    let expected: Vec<_> = [1, 2, 3, 5]
        .into_iter()
        .flat_map(|origin| (1..=4).map(move |to| vec![origin, to]))
        .collect();
    crate::cases::check(
        ORIGINAL,
        "a_closure_reaches_each_entity_once_ascending",
        &expected,
        &reached,
    );
    edges.push([6, 7, 0]);
    for residual in [false, true] {
        let whole = output(&mut joined(&edges, &edges, residual, true)?)?;
        let mut run = joined(&edges, &edges, residual, false)?;
        let seeded = output(&mut run)?;
        let NodeTable::Materialized(traced) = crate::test_dispatch::execute_with_driver_cursors(
            Off,
            joined(&edges, &edges, residual, false)?,
        )?
        else {
            panic!("seeded joint projection must publish rows")
        };
        assert_eq!(traced.rows_as_words(), whole);
        assert!(matches!(run.worker.table(0.into()), NodeTable::Absent));
        assert!(whole.first().is_some_and(|pair| pair.len() == 2));
        if residual {
            assert_eq!(whole, seeded);
        } else {
            crate::cases::check(
                ORIGINAL,
                "a_seeded_closure_answers_what_the_join_over_the_whole_closure_answers",
                &whole,
                &seeded,
            );
        }
    }
    for (label, count, bound, repeats) in [
        (
            "a_seeded_closure_never_walks_an_unbound_source",
            1_000,
            &[3_u64, 700][..],
            1,
        ),
        ("a_bound_source_is_walked_once", 10, &[4_u64][..], 100),
    ] {
        let chain_edges = chains(count, 10);
        let seeds: Vec<_> = bound
            .iter()
            .flat_map(|&chain| std::iter::repeat_n([chain * 11, 0, 0], repeats))
            .collect();
        let mut work = joined(&chain_edges, &seeds, false, false)?;
        let actual = output(&mut work)?;
        let expected_reach: Vec<_> = seeds
            .iter()
            .flat_map(|&[origin, _, _]| (1..=10).map(move |dist| vec![origin, origin + dist]))
            .collect();
        assert_eq!(actual, expected_reach);
        assert!(matches!(work.worker.table(0.into()), NodeTable::Absent));
        crate::cases::check(
            ORIGINAL,
            label,
            &[bound.len().into(), (10 * bound.len()).into()],
            &crate::kernels::concepts::traversal::service::cached_reach(
                &work.worker.frame().scratch.graph,
            ),
        );
    }
    Ok(())
}

/// The original driver and edge filters fail on distinct rows with distinct patterns.
fn check_graph_fault_order() -> Result<(), OperatorFault> {
    let fixture_words = ryo_symbols::factory::new(Off);
    let defines = crate::test_streams::defines_shape();
    let schema: Shape = [
        ("parent", CellKind::Node),
        ("child", CellKind::Node),
        ("ordinal", CellKind::Number),
        ("field", CellKind::Symbol),
        ("file", CellKind::File),
    ]
    .map(|(text, kind)| ShapeColumn {
        name: name(text),
        kind,
    })
    .to_vec()
    .into();
    let mut dictionary = fixture_words.layer(&FrozenDictionary::default());
    let [valid, driver_fault, edge_fault] = ["f", "(", "["].map(|pattern| {
        u64::from(u32::from(
            fixture_words.intern(&mut dictionary, pattern.as_bytes().into()),
        ))
    });
    let left_rows: [[u64; 7]; 6] = std::array::from_fn(|row| {
        let parent = u64::try_from(row).unwrap() + 1;
        let field = if row == 1 { driver_fault } else { valid };
        [parent, field, field, field, parent, 0, 0]
    });
    let edge_rows: [[u64; 5]; 6] = std::array::from_fn(|row| {
        let parent = u64::try_from(row).unwrap() + 1;
        [
            parent,
            parent + 1,
            0,
            if row == 4 { edge_fault } else { valid },
            0,
        ]
    });
    let driver = TestTable::from_rows(&defines, &left_rows.each_ref().map(<[u64; 7]>::as_slice));
    let edges = TestTable::from_rows(&schema, &edge_rows.each_ref().map(<[u64; 5]>::as_slice));
    let driver_filter = self_match("name");
    let edge_filter = self_match("field");
    let closed = closure(false);
    let select = join("node", false);
    let mut work = test_worker::using_dictionary(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &[
            (&driver_filter, &[PlanInput::Relation(0.into())]),
            (&edge_filter, &[PlanInput::Relation(1.into())]),
            (&closed, &[PlanInput::Node(1.into())]),
            (
                &select,
                &[PlanInput::Node(0.into()), PlanInput::Node(2.into())],
            ),
        ],
        &[defines, schema],
        vec![driver, edges],
        Off,
        dictionary,
    )?;
    let driver_refusal = test_worker::at(&mut work, 0.into()).expect_err("malformed driving row");
    work.worker.ended();
    let edge_refusal = test_worker::at(&mut work, 1.into()).expect_err("malformed edge row");
    work.worker.ended();
    assert!(matches!(
        (&driver_refusal, &edge_refusal),
        (
            OperatorFault::InvalidPattern(_),
            OperatorFault::InvalidPattern(_)
        )
    ));
    assert_ne!(driver_refusal, edge_refusal);
    let both = test_worker::execute(&mut work).expect_err("both inputs malformed");
    work.worker.ended();
    work.worker.protect(&[2.into()]);
    let ordinary =
        test_worker::execute(&mut work).expect_err("protected closure and malformed inputs");
    crate::cases::check(
        ORIGINAL,
        "a_graph_kernel_raises_its_edges_fault_first",
        &(&driver_refusal, &driver_refusal),
        &(&both, &ordinary),
    );
    Ok(())
}

/// A plain two-input join must not ask a refusing partner when its driver is empty.
#[test]
fn empty_ordinary_join_skips_its_refusing_partner() -> Result<(), OperatorFault> {
    let shape = shape();
    for seeds in [Vec::new(), vec![[1, 2, 0]]] {
        let mut run = test_worker::restore(
            crate::builder::empty_tree(),
            ryo_symbols::factory::new(Off),
            &join("parent", false),
            [PlanInput::Relation(0.into()), PlanInput::Relation(1.into())],
            &[shape.clone(), shape.clone()],
            vec![table(&shape, &seeds), table(&shape, &[[1, 2, 0]])],
            Off,
        )?;
        let mut provider = Observed {
            input: &mut run.input,
            reads: RefCell::default(),
            fills: Vec::new(),
            supply: Supply::Refuse(1.into()),
            external: Cell::default(),
        };
        let result = file_run::new(&mut run.worker, &mut provider, &mut run.context)
            .run(&run.plan, run.node);
        if seeds.is_empty() {
            result?;
            assert!(matches!(run.worker.table(run.node), NodeTable::Empty));
            assert_eq!(provider.fills, [0]);
        } else {
            assert_eq!(result, Err(OperatorFault::NotRun));
            assert_eq!(provider.fills, [0, 1]);
        }
    }
    Ok(())
}

#[test]
fn seeded_select_opens_one_graph_index_on_the_selected_recorder() -> Result<(), OperatorFault> {
    let schema = shape();
    let kit = Recorder::default();
    let mut work = test_worker::restore_graph(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &[
            (&closure(false), &[PlanInput::Relation(1.into())]),
            (
                &join("parent", false),
                &[PlanInput::Relation(0.into()), PlanInput::Node(0.into())],
            ),
        ],
        &[schema.clone(), schema.clone()],
        vec![
            table(&schema, &[[1, 0, 0], [2, 0, 0]]),
            table(&schema, &[[1, 2, 0], [2, 3, 0]]),
        ],
        kit.clone(),
    )?;
    assert_eq!(output(&mut work)?, [[1, 2], [1, 3], [2, 3]]);
    assert_eq!(u64::from(work.worker.counts().step_runs), 1);
    let snapshot = kit.snapshot().expect("seeded select closed");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points["operators.kernel.closure.adjacency"].calls, 1);
    assert_eq!(
        points["ryo_operators::kernels::concepts::seeded_projection::service::project_seed"].calls,
        1
    );
    assert!(
        !points.contains_key("ryo_operators::kernels::concepts::traversal::service::index_graph")
    );
    Ok(())
}
