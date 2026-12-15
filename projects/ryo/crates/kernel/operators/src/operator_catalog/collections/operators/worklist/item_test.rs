//! Historical queued-walk and finite lattice checks through the real column-based execution.
use super::item::run;
use super::types::WorkQueue;
use crate::cases::check;
use crate::operator_catalog::collections::operators::interface::OperatorsItem as _;
use crate::operator_catalog::types::WorklistArguments;
use crate::test_tables::{TestTable, TestWriter};
use crate::{OperatorCall, OperatorFault, StepInputs};
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::interface::LookupServicePort as _;
use ryo_symbols::lookup::types::TextLookup;
use ryo_table::{
    table::{
        schema::Shape,
        types::{CellKind, ShapeColumn},
    },
    table_write::interface::TableWriteServicePort as _,
};

const QUEUED: &str = "crates/ryo/crates/operators/src/domain/physical_plan/collections/kernels/queued_walk/item_test.rs";

/// Bind columns by their role even when their physical ordinals differ.
fn declaration() -> WorklistArguments {
    let name = |text: &str| text.to_owned().into();
    WorklistArguments {
        from: 0.into(),
        edges: 1.into(),
        lattice: 2.into(),
        root: name("root"),
        state: name("state"),
        source: name("source"),
        destination: name("target"),
        order: name("rank"),
        before: name("before"),
        after: name("after"),
        output: name("reached"),
        lower: name("lo"),
        upper: name("hi"),
        root_keys: vec![name("root_key")],
        edge_keys: vec![name("edge_key")],
        written_inputs: StepInputs(vec![0.into(), 1.into(), 2.into()]),
    }
}

/// Build a schema from the caller's column order and state kind.
fn schema(names: &[(&str, CellKind)]) -> Shape {
    names
        .iter()
        .map(|&(text, kind)| ShapeColumn {
            name: text.to_owned().into(),
            kind,
        })
        .collect::<Vec<_>>()
        .into()
}

/// Use a deliberately reordered edge/lattice schema and one independent output writer.
fn execute(
    state: CellKind,
    roots: &[&[u64]],
    edges: &[&[u64]],
    lattice: &[&[u64]],
) -> Result<Vec<Vec<u64>>, OperatorFault> {
    let number = CellKind::Number;
    let root_shape = schema(&[("root", number), ("state", state), ("root_key", number)]);
    let edge_shape = schema(&[
        ("after", state),
        ("before", state),
        ("rank", number),
        ("target", number),
        ("source", number),
        ("edge_key", number),
    ]);
    let lattice_shape = schema(&[("hi", state), ("lo", state)]);
    let declaration = declaration();
    let mut out = TestWriter::new(&super::factory::new(&declaration).shape(&[
        &root_shape,
        &edge_shape,
        &lattice_shape,
    ])?);
    run(
        &declaration,
        crate::operator_catalog::concepts::columns::schema::ShapedInput {
            rows: &TestTable::from_rows(&root_shape, roots).reader(),
            shape: &root_shape,
        },
        crate::operator_catalog::concepts::columns::schema::ShapedInput {
            rows: &TestTable::from_rows(&edge_shape, edges).reader(),
            shape: &edge_shape,
        },
        crate::operator_catalog::concepts::columns::schema::ShapedInput {
            rows: &TestTable::from_rows(&lattice_shape, lattice).reader(),
            shape: &lattice_shape,
        },
        &mut out,
        &mut WorkQueue::default(),
    )?;
    Ok(out.finish().rows_as_words())
}

#[test]
fn domain_worklist_service_test_succeeds() {
    let result = execute(
        CellKind::Number,
        &[&[1, 0, 7]],
        &[&[1, 0, 4, 2, 1, 7], &[0, 0, 2, 3, 1, 8]],
        &[&[1, 0]],
    );
    check(
        "crates/ryo/crates/operators/src/domain/worklist/service_test.rs",
        "a_worklist_reads_its_columns_in_order",
        &Ok(vec![vec![7, 1, 1, 2, 4, 0, 1]]),
        &result,
    );
}

#[test]
fn domain_physical_plan_collections_kernels_queued_walk_item_test_succeeds() {
    let point = "operators.kernel.worklist";
    check(
        QUEUED,
        "a_union_does_not_run_it",
        &Ok(false),
        &crate::test_dispatch::union_entered(point),
    );
    let number = CellKind::Number;
    let roots = schema(&[("root", number), ("state", number), ("root_key", number)]);
    let edges = schema(&[
        ("after", number),
        ("before", number),
        ("rank", number),
        ("target", number),
        ("source", number),
        ("edge_key", number),
    ]);
    let lattice = schema(&[("hi", number), ("lo", number)]);
    let entered = crate::test_dispatch::entered_kernel(
        &OperatorCall::Worklist(declaration()),
        &[
            (&roots, &[&[1, 0, 7]]),
            (&edges, &[&[1, 0, 4, 2, 1, 7]]),
            (&lattice, &[&[1, 0]]),
        ],
        &[&[7, 1, 1, 2, 4, 0, 1]],
        point,
    );
    check(
        QUEUED,
        "only_a_worklist_lowering_runs_the_queued_walk_kernel",
        &Ok(true),
        &entered,
    );
}

#[test]
fn canonical_text_state_joins_with_its_original_name() {
    let fixture_words = ryo_symbols::factory::new(instrumentation::Off);
    let mut dict = fixture_words.layer(&ryo_symbols::lookup::types::FrozenDictionary::default());
    let least = u64::from(u32::from(
        fixture_words.intern(&mut dict, b"least".as_slice().into()),
    ));
    let made = fixture_words.intern(&mut dict, b"made".as_slice().into());
    let TextLookup::Found(name) = fixture_words.find(
        &dict,
        ryo_symbols::lookup::types::TextBytes::from(&dict[made]),
    ) else {
        panic!("missing canonical state")
    };
    let symbol = u64::from(u32::from(made));
    let from_name = u64::from(u32::from(name));
    let rows = execute(
        CellKind::Symbol,
        &[&[1, symbol, 7]],
        &[&[least, from_name, 0, 1, 1, 7]],
        &[&[from_name, least]],
    );
    check(
        QUEUED,
        "a_text_state_and_its_name_are_one_state",
        &Ok(vec![vec![7, 1, 1, 1, 0, symbol, symbol]]),
        &rows,
    );
}

#[test]
fn cycles_and_multiple_minimal_upper_bounds_are_refused() {
    for bounds in [
        vec![&[1, 0][..], &[0, 1]],
        vec![&[1, 0], &[2, 0], &[3, 1], &[3, 2], &[4, 1], &[4, 2]],
    ] {
        assert_eq!(
            execute(CellKind::Number, &[], &[], &bounds),
            Err(OperatorFault::NotALattice)
        );
    }
    let diamond = execute(
        CellKind::Number,
        &[&[1, 1, 7], &[1, 2, 7]],
        &[&[3, 3, 0, 2, 1, 7]],
        &[&[1, 0], &[2, 0], &[3, 1], &[3, 2]],
    );
    assert_eq!(diamond, Ok(vec![vec![7, 1, 1, 2, 0, 3, 3]]));
}

#[test]
fn operator_contract() {
    crate::cases::check_operator(
        &crate::cases::operator_calls(),
        crate::cases::sample!(Worklist, super::factory::new),
        crate::OperatorName::Worklist,
        &[0, 1, 2],
        crate::cases::projected(&[
            ("node", CellKind::Node),
            ("parent", CellKind::Node),
            ("child", CellKind::Node),
            ("order", CellKind::Number),
            ("state", CellKind::Number),
            ("output", CellKind::Number),
        ]),
        crate::cases::Recipe::Read,
    );
}

/// Check the schema through the private worklist operations.
pub(crate) fn check_lattice(
    scratch: &mut crate::operator_catalog::concepts::worklist_lattice::schema::Lattice,
) {
    use super::item::{bottom, join_states, read_lattice, state_id, state_word};

    let shape = Shape::from(vec![
        ShapeColumn {
            name: String::from("lo").into(),
            kind: CellKind::Number,
        },
        ShapeColumn {
            name: String::from("hi").into(),
            kind: CellKind::Number,
        },
    ]);
    let chain = TestTable::from_rows(&shape, &[&[0, 1], &[1, 2]]);
    let chain_reader = chain.reader();
    let order = read_lattice(scratch, &chain_reader, 0.into(), 1.into())
        .expect("valid chain")
        .expect("nonempty lattice");
    let low = bottom(&order);
    let mid = state_id(&order, 1.into()).expect("mid state");
    let top = state_id(&order, 2.into()).expect("top state");
    assert_eq!(state_word(&order, low).expect("bottom word"), 0.into());
    assert_eq!(join_states(&order, low, mid).expect("join"), mid);
    assert_eq!(join_states(&order, mid, top).expect("join"), top);

    let cycle = TestTable::from_rows(&shape, &[&[0, 1], &[1, 0]]);
    let cycle_reader = cycle.reader();
    assert!(matches!(
        read_lattice(scratch, &cycle_reader, 0.into(), 1.into()),
        Err(OperatorFault::NotALattice)
    ));
}

/// Check the schema through the private worklist operations.
pub(crate) fn check_traversal(
    traversal: &mut crate::operator_catalog::concepts::worklist_traversal::schema::Traversal,
) {
    use super::item::{bottom, emit, next, reach, read_lattice, start, state};
    use crate::operator_catalog::concepts::worklist_lattice::schema::Lattice;
    use crate::operator_catalog::concepts::worklist_traversal::schema::{
        Scheduled, TransitionOutput,
    };
    use crate::test_tables::Store;
    use ryo_table::{
        table_columns::interface::TableColumnsServicePort as _,
        worker_tables::interface::WorkerTablesServicePort as _,
    };

    let lattice_shape = Shape::from(vec![
        ShapeColumn {
            name: String::from("lo").into(),
            kind: CellKind::Number,
        },
        ShapeColumn {
            name: String::from("hi").into(),
            kind: CellKind::Number,
        },
    ]);
    let lattice_table = TestTable::from_rows(&lattice_shape, &[&[0, 1]]);
    let lattice_reader = lattice_table.reader();
    let mut lattice = Lattice::default();
    let order = read_lattice(&mut lattice, &lattice_reader, 0.into(), 1.into())
        .expect("valid lattice")
        .expect("nonempty");
    start(traversal, 0.into(), 10.into(), bottom(&order));
    assert!(matches!(next(traversal), Some(Scheduled::Root(_))));
    assert_eq!(
        state(traversal, 10.into()).expect("root state"),
        bottom(&order)
    );
    let reached = reach(traversal, &order, 0.into(), 20.into(), 1.into())
        .expect("valid reach")
        .expect("first transition emits");
    assert!(matches!(next(traversal), Some(Scheduled::Target(_))));
    assert!(
        reach(traversal, &order, 0.into(), 20.into(), 1.into())
            .expect("repeat reach")
            .is_none()
    );
    assert_ne!(reached, bottom(&order));

    let key_shape = Shape::from(vec![ShapeColumn {
        name: String::from("k").into(),
        kind: CellKind::Number,
    }]);
    let key_table = TestTable::from_rows(&key_shape, &[&[7]]);
    let reader = key_table.reader();
    let keys = [reader.column(0.into())];
    let mut store = Store::<false>::default();
    let out_shape = Shape::from(
        ["k", "root", "from", "to", "rank", "before", "after"]
            .map(|name| ShapeColumn {
                name: String::from(name).into(),
                kind: CellKind::Number,
            })
            .to_vec(),
    );
    let prepared = store.prepare(&out_shape);
    let mut writer = store.write(&prepared, 1.into());
    emit(
        &mut writer,
        &[CellKind::Number],
        0.into(),
        &keys,
        &TransitionOutput {
            origin: 10.into(),
            from: 10.into(),
            to: 20.into(),
            rank: 1.into(),
            before: 0.into(),
            reached: 1.into(),
            kinds: [CellKind::Number, CellKind::Number],
        },
    );
    let table = ryo_table::table_write::interface::TableWriteServicePort::finish(writer);
    assert_eq!(table.rows_as_words(), vec![vec![7, 10, 10, 20, 1, 0, 1]]);
}
