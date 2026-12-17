//! Historical queued-walk and finite lattice checks through the real column-based execution.
use super::types::WorkQueue;
use crate::cases::Recipe;
use crate::kernels::concepts::physical_bindings::interface::PhysicalBindingsServicePort as _;
use crate::kernels::concepts::scan_bindings::interface::ScanBindingsServicePort as _;
use crate::kernels::concepts::traversal_binding::types::QueueLoan;
use crate::kernels::concepts::worker_policies::interface::WorkerPoliciesServicePort as _;
use crate::operator_catalog::collections::operators::interface::OperatorsItem as _;
use crate::operator_catalog::concepts::paired_columns::service_test as pairs;
use crate::operator_catalog::concepts::worklist_execution::interface::WorklistExecutionServicePort as _;
use crate::operator_catalog::types::WorklistArguments;
use crate::test_tables::{TestTable, TestWriter};
use crate::{
    operands::types::StepInputs, operator_catalog::errors::OperatorFault,
    operator_catalog::types::OperatorCall, operator_catalog::types::OperatorName,
};
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::interface::LookupServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextLookup};
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_table::table_write::interface::TableWriteServicePort as _;

const QUEUED: &str = "crates/ryo/crates/operators/src/domain/physical_plan/collections/kernels/queued_walk/item_test.rs";

/// Bind columns by their role even when their physical ordinals differ.
pub(crate) fn declaration() -> WorklistArguments {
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
pub(crate) fn schema(names: &[(&str, CellKind)]) -> Shape {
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
    let worker = crate::test_kernels::worker(crate::kernel_fixture::symbols(Off), Off);
    let root_table = TestTable::from_rows(&root_shape, roots);
    let edge_table = TestTable::from_rows(&edge_shape, edges);
    let bound_table = TestTable::from_rows(&lattice_shape, lattice);
    let mut queue = WorkQueue::default();
    let bound_reader = bound_table.reader();
    crate::test_kernels::open_worklist(
        worker.policies().scans().worklist(),
        QueueLoan::from((
            pairs::open(
                &worker,
                &root_table.reader(),
                &edge_table.reader(),
                [],
                &mut out,
            ),
            &bound_reader,
            &mut queue,
        )),
    )
    .run_worklist(
        &declaration,
        &[root_shape, edge_shape, lattice_shape],
        [0.into(), 1.into(), 2.into()],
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
    crate::cases::check(
        "crates/ryo/crates/operators/src/domain/worklist/service_test.rs",
        "a_worklist_reads_its_columns_in_order",
        &Ok(vec![vec![7, 1, 1, 2, 4, 0, 1]]),
        &result,
    );
}

#[test]
fn domain_physical_plan_collections_kernels_queued_walk_item_test_succeeds() {
    let point = "operators.kernel.worklist";
    crate::cases::check(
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
    crate::cases::check(
        QUEUED,
        "only_a_worklist_lowering_runs_the_queued_walk_kernel",
        &Ok(true),
        &entered,
    );
}

#[test]
fn canonical_text_state_joins_with_its_original_name() {
    let fixture_words = crate::kernel_fixture::symbols(Off);
    let mut dict = fixture_words.layer(&FrozenDictionary::default());
    let least = u64::from(u32::from(
        fixture_words.intern(&mut dict, b"least".as_slice().into()),
    ));
    let made = fixture_words.intern(&mut dict, b"made".as_slice().into());
    let TextLookup::Found(name) = fixture_words.find(&dict, TextBytes::from(&dict[made])) else {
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
    crate::cases::check(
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
        operator_sample!(Worklist, super::factory::new),
        OperatorName::Worklist,
        &[0, 1, 2],
        crate::cases::projected(&[
            ("node", CellKind::Node),
            ("parent", CellKind::Node),
            ("child", CellKind::Node),
            ("order", CellKind::Number),
            ("state", CellKind::Number),
            ("output", CellKind::Number),
        ]),
        Recipe::Read,
    );
}

#[test]
fn wrong_edge_partition_cannot_reach_the_root_even_when_source_and_state_match() {
    assert_eq!(
        execute(
            CellKind::Number,
            &[&[10, 0, 7]],
            &[&[1, 0, 1, 20, 10, 8]],
            &[&[1, 0]]
        ),
        Ok(Vec::new())
    );
}
