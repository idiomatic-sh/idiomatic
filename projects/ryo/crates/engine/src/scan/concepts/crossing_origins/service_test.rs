//! Contract and unit tests for `CrossingOriginsServicePort`, `CrossingRegistry`, and `CarryBatch`.
use super::interface::{CrossingOriginsServicePort, CrossingTablesServicePort as _};
use super::types::{
    BatchPopulation, CarryBatch, CarryRestriction, CarryTableOwnership, CrossingLookup,
    CrossingOutput, CrossingRegistry, CrossingSlot, StageCarry,
};
use crate::scan::service_test;
use crate::scan::service_test::fake_store::Store;
use crate::scan::types::{CarriedBlock, CarriedInput};
use instrumentation::Off;
use ryo_operators::prepare::types::{
    ColumnSet, PreparedProgram, RuleOrdinal, StepScope, SubjectScope,
};
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::steps::types::StepNumber;
use ryo_operators::worker_frame::interface::WorkerFrameServicePort as _;
use ryo_operators::worker_write::interface::WorkerWriteServicePort as _;
use ryo_plan::lower::types::{BindingNumber, StepNodes};
use ryo_plan::partition::types::{Crossing, CrossingBound, Cut, RuleCut};
use ryo_programs::bind::types::{
    BindEntry, BoundCrossing, BoundEmit, BoundParts, BoundPrograms, BoundRule, RuleReads,
};
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, CellWord, ColumnName, Count, RowCount, ShapeColumn};
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::tables::types::WorkerShare;
use std::collections::BTreeMap;

fn check<C>(origins: &C)
where
    C: CrossingOriginsServicePort,
{
    let binding_a = BindingNumber(Count::from(0_usize));
    let binding_b = BindingNumber(Count::from(1_usize));
    let shape = Shape::from(vec![ShapeColumn {
        name: ColumnName::from("id".to_owned()),
        kind: CellKind::Number,
    }]);
    let bound = sample_bound_programs(binding_a, binding_b, &shape);

    let mut registry = CrossingRegistry::default();
    origins.register(&mut registry, &bound, binding_a);
    origins.register(&mut registry, &bound, binding_b);
    assert_registered_outputs(origins, &registry, binding_a, binding_b);
    assert_carry_batch_staging(origins, &shape);
}

fn sample_bound_programs(
    binding_a: BindingNumber,
    binding_b: BindingNumber,
    shape: &Shape,
) -> BoundPrograms {
    let mut node_map = BTreeMap::new();
    let _old_a = node_map.insert(binding_a, vec![0_u32.into()]);
    let _old_b = node_map.insert(binding_b, vec![0_u32.into()]);
    let shared_crossing = Crossing {
        step: StepNumber::from(0_usize),
        columns: ColumnSet(Box::new([ColumnNumber::from(0_u32)])),
        keys: Vec::new(),
        bound: CrossingBound::All,
        subject: SubjectScope::AllRows,
        shape: shape.clone(),
    };
    let demanded_crossing = Crossing {
        bound: CrossingBound::BelowAncestorDomain(StepNumber::from(0_usize)),
        ..shared_crossing.clone()
    };
    let make_entry = |binding: BindingNumber, crossings: Vec<Crossing>| BindEntry {
        rule: RuleOrdinal::from(0_u32),
        binding,
        result: Ok(BoundRule {
            emit: BoundEmit {
                node: 0_u32.into(),
                subject: ColumnNumber::from(0_u32),
                key: Box::new([]),
            },
            cut: RuleCut::Split(Cut {
                steps: vec![StepScope::PerFile],
                crossing: crossings,
                emit: StepScope::CrossFile,
            }),
            reads: RuleReads {
                filled: Box::new([]),
                declared: Box::new([]),
                tree: Box::new([]),
                hosted: Box::new([]),
            },
            crossings: Box::new([BoundCrossing { keys: Box::new([]) }]),
        }),
    };
    BoundPrograms::from(BoundParts {
        plan: PreparedProgram::default(),
        nodes: StepNodes::from(node_map),
        inputs: Vec::new(),
        bindings: vec![
            make_entry(
                binding_a,
                vec![shared_crossing.clone(), demanded_crossing.clone()],
            ),
            make_entry(binding_b, vec![shared_crossing, demanded_crossing]),
        ],
    })
}

fn assert_registered_outputs<C>(
    origins: &C,
    registry: &CrossingRegistry,
    binding_a: BindingNumber,
    binding_b: BindingNumber,
) where
    C: CrossingOriginsServicePort,
{
    let out_a = origins.output_of(
        registry,
        CrossingSlot {
            binding: binding_a,
            index: Count::from(0_usize),
        },
    );
    let out_b = origins.output_of(
        registry,
        CrossingSlot {
            binding: binding_b,
            index: Count::from(0_usize),
        },
    );
    let demanded_a = origins.output_of(
        registry,
        CrossingSlot {
            binding: binding_a,
            index: Count::from(1_usize),
        },
    );
    let demanded_b = origins.output_of(
        registry,
        CrossingSlot {
            binding: binding_b,
            index: Count::from(1_usize),
        },
    );
    assert_eq!(out_a, CrossingLookup::Registered(CrossingOutput(0_usize)));
    assert_eq!(out_a, out_b);
    assert_eq!(
        demanded_a,
        CrossingLookup::Registered(CrossingOutput(1_usize))
    );
    assert_eq!(demanded_a, demanded_b);
    assert_ne!(out_a, demanded_a);
}

fn assert_carry_batch_staging<C>(origins: &C, shape: &Shape)
where
    C: CrossingOriginsServicePort,
{
    let factory = Store::default();
    let reader_store = factory.worker(WorkerShare(Count::from(1_usize)));
    let mut buffers = service_test::worker(factory.worker(WorkerShare(Count::from(1_usize))));
    let prepared = buffers.writes().prepare(shape);
    let mut writer = buffers.writes().write(&prepared, RowCount::from(1_usize));
    writer.row(&[CellWord::from(7_u64)]);
    let table = writer.finish();
    let rows = {
        let mut table_writes = buffers.writes();
        C::Tables::from((origins, &reader_store, &mut table_writes)).table_row_count(&table)
    };
    assert_eq!(rows, RowCount::from(1_usize));

    let cols = [ColumnNumber::from(0_u32)];
    let mut batch = CarryBatch::default();
    let mut next_block = CarriedBlock::from(0_u32);
    assert_eq!(origins.population(&batch), BatchPopulation::Empty);
    let stage_one = |target_batch: &mut CarryBatch<_>,
                     block_cursor: &mut CarriedBlock,
                     output: CrossingLookup,
                     restriction: CarryRestriction,
                     row_count: RowCount,
                     table_arg,
                     ownership: CarryTableOwnership| {
        origins.stage_entry(
            target_batch,
            StageCarry {
                output,
                restriction,
                table: table_arg,
                row_count,
                retained: &cols,
                ownership,
            },
            block_cursor,
        )
    };
    let first = stage_one(
        &mut batch,
        &mut next_block,
        CrossingLookup::Registered(CrossingOutput(0_usize)),
        CarryRestriction::Unrestricted,
        rows,
        table.clone(),
        CarryTableOwnership::Borrowed,
    );
    let second = stage_one(
        &mut batch,
        &mut next_block,
        CrossingLookup::Registered(CrossingOutput(0_usize)),
        CarryRestriction::Unrestricted,
        rows,
        table.clone(),
        CarryTableOwnership::Borrowed,
    );
    let restricted = stage_one(
        &mut batch,
        &mut next_block,
        CrossingLookup::Registered(CrossingOutput(0_usize)),
        CarryRestriction::Restricted,
        rows,
        table.clone(),
        CarryTableOwnership::Borrowed,
    );
    let empty = stage_one(
        &mut batch,
        &mut next_block,
        CrossingLookup::Unregistered,
        CarryRestriction::Unrestricted,
        RowCount::from(0_usize),
        table,
        CarryTableOwnership::Borrowed,
    );

    assert_eq!(first, CarriedInput::Block(CarriedBlock::from(0_u32)));
    assert_eq!(second, first);
    assert_eq!(restricted, CarriedInput::Block(CarriedBlock::from(1_u32)));
    assert_eq!(empty, CarriedInput::Empty);
    assert_eq!(batch.staged.len(), 2_usize);
    assert!(
        batch
            .staged
            .iter()
            .map(|carried| (u32::from(carried.block), carried.retained.as_ref()))
            .eq([(0_u32, cols.as_slice()), (1_u32, cols.as_slice())])
    );

    assert_owned_cross_group_release(
        origins,
        &reader_store,
        &mut buffers,
        shape,
        &cols,
        &mut next_block,
    );
}

fn assert_owned_cross_group_release<C, R>(
    origins: &C,
    reader_store: &Store,
    buffers: &mut R,
    shape: &Shape,
    cols: &[ColumnNumber],
    next_block: &mut CarriedBlock,
) where
    C: CrossingOriginsServicePort,
    R: RunServicePort<Store>,
{
    let mut second_group_batch = CarryBatch::default();
    let table2 = {
        let mut write_buf = buffers.writes();
        let prep = write_buf.prepare(shape);
        let mut row_sink = write_buf.write(&prep, RowCount::from(1_usize));
        row_sink.row(&[CellWord::from(9_u64)]);
        row_sink.finish()
    };
    let group2_block = origins.stage_entry(
        &mut second_group_batch,
        StageCarry {
            output: CrossingLookup::Unregistered,
            restriction: CarryRestriction::Restricted,
            table: table2,
            row_count: RowCount::from(1_usize),
            retained: cols,
            ownership: CarryTableOwnership::Owned,
        },
        next_block,
    );
    assert_eq!(
        group2_block,
        CarriedInput::Block(CarriedBlock::from(2_u32)),
        "carry block numbers must never collide across groups in the same file"
    );
    let mut release_writes = buffers.writes();
    C::Tables::from((origins, reader_store, &mut release_writes)).release_owned(second_group_batch);
}

#[test]
fn registry_deduplicates_unrestricted_identical_crossings_and_stages_carry_batch() {
    check(&super::factory::new(Off));
}
