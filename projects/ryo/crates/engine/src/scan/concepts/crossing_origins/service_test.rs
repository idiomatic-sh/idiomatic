//! Unit tests for `CrossingRegistry` and `CarryBatch`.
use super::interface::CrossingOriginsServicePort as _;
use super::service;
use super::types::{
    BatchPopulation, CarryBatch, CarryRestriction, CarryTableOwnership, CrossingOutput,
    CrossingRegistry, CrossingSlot, StageCarry,
};
use crate::scan::service_test::fake_store::Store;
use crate::scan::service_test::worker;
use crate::scan::types::{CarriedBlock, CarriedInput};
use instrumentation::Off;
use ryo_operators::prepare::types::ColumnSet;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::prepare::types::StepScope;
use ryo_operators::prepare::types::SubjectScope;
use ryo_operators::steps::types::StepNumber;
use ryo_operators::worker_frame::interface::WorkerFrameServicePort as _;
use ryo_operators::worker_write::interface::WorkerWriteServicePort as _;
use ryo_plan::lower::types::{BindingNumber, StepNodes};
use ryo_plan::partition::types::{Crossing, CrossingBound, Cut, RuleCut};
use ryo_programs::bind::types::BindEntry;
use ryo_programs::bind::types::BoundCrossing;
use ryo_programs::bind::types::BoundEmit;
use ryo_programs::bind::types::BoundPrograms;
use ryo_programs::bind::types::BoundRule;
use ryo_programs::bind::types::RuleReads;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, CellWord, ColumnName, Count, RowCount, ShapeColumn};
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::tables::types::WorkerShare;
use std::collections::BTreeMap;

#[test]
fn registry_deduplicates_unrestricted_identical_crossings_and_skips_demanded() {
    let binding_a = BindingNumber(Count::from(0_usize));
    let binding_b = BindingNumber(Count::from(1_usize));
    let mut node_map = BTreeMap::new();
    let _old_a = node_map.insert(binding_a, vec![0_u32.into()]);
    let _old_b = node_map.insert(binding_b, vec![0_u32.into()]);
    let step_nodes = StepNodes::from(node_map);
    let shape = Shape::from(vec![ShapeColumn {
        name: ColumnName::from("id".to_owned()),
        kind: CellKind::Number,
    }]);
    let shared_crossing = Crossing {
        step: StepNumber::from(0_usize),
        columns: ColumnSet(Box::new([ColumnNumber::from(0_u32)])),
        keys: Vec::new(),
        bound: CrossingBound::All,
        subject: SubjectScope::AllRows,
        shape,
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
    let bound = BoundPrograms::from(ryo_programs::bind::types::BoundParts {
        plan: PreparedProgram::default(),
        nodes: step_nodes,
        inputs: Vec::new(),
        bindings: vec![
            make_entry(
                binding_a,
                vec![shared_crossing.clone(), demanded_crossing.clone()],
            ),
            make_entry(binding_b, vec![shared_crossing, demanded_crossing]),
        ],
    });

    let mut registry = CrossingRegistry::default();
    let origins = super::factory::new(Off);
    origins.register(&mut registry, &bound, binding_a);
    origins.register(&mut registry, &bound, binding_b);
    let out_a = registry.output_of(CrossingSlot {
        binding: binding_a,
        index: Count::from(0_usize),
    });
    let out_b = registry.output_of(CrossingSlot {
        binding: binding_b,
        index: Count::from(0_usize),
    });
    let demanded_a = registry.output_of(CrossingSlot {
        binding: binding_a,
        index: Count::from(1_usize),
    });
    let demanded_b = registry.output_of(CrossingSlot {
        binding: binding_b,
        index: Count::from(1_usize),
    });
    assert_eq!(out_a, Some(CrossingOutput(0_u32)));
    assert_eq!(out_a, out_b);
    assert_eq!(demanded_a, Some(CrossingOutput(1_u32)));
    assert_eq!(demanded_a, demanded_b);
    assert_ne!(out_a, demanded_a);
}

#[test]
fn carry_batch_shares_only_unrestricted_registered_outputs() {
    type TestStore = Store;
    let factory = Store::default();
    let mut buffers = worker(factory.worker(WorkerShare(Count::from(1_usize))));
    let shape = Shape::from(vec![ShapeColumn {
        name: ColumnName::from("id".to_owned()),
        kind: CellKind::Number,
    }]);
    let prepared = buffers.writes().prepare(&shape);
    let mut writer = buffers.writes().write(&prepared, RowCount::from(1_usize));
    writer.row(&[CellWord::from(7_u64)]);
    let table = writer.finish();
    let rows = service::table_row_count(&mut buffers, &table);
    assert_eq!(rows, RowCount::from(1_usize));

    let cols = [ColumnNumber::from(0_u32)];
    let mut batch = CarryBatch::<TestStore>::default();
    let mut next_block = CarriedBlock::from(0_u32);
    assert_eq!(batch.population(), BatchPopulation::Empty);
    let first = batch.stage_entry(
        StageCarry {
            output: Some(CrossingOutput(0_u32)),
            restriction: CarryRestriction::Unrestricted,
            table: table.clone(),
            row_count: rows,
            retained: &cols,
            ownership: CarryTableOwnership::Borrowed,
        },
        &mut next_block,
    );
    let second = batch.stage_entry(
        StageCarry {
            output: Some(CrossingOutput(0_u32)),
            restriction: CarryRestriction::Unrestricted,
            table: table.clone(),
            row_count: rows,
            retained: &cols,
            ownership: CarryTableOwnership::Borrowed,
        },
        &mut next_block,
    );
    let restricted = batch.stage_entry(
        StageCarry {
            output: Some(CrossingOutput(0_u32)),
            restriction: CarryRestriction::Restricted,
            table: table.clone(),
            row_count: rows,
            retained: &cols,
            ownership: CarryTableOwnership::Borrowed,
        },
        &mut next_block,
    );
    let empty = batch.stage_entry(
        StageCarry {
            output: None,
            restriction: CarryRestriction::Unrestricted,
            table,
            row_count: RowCount::from(0_usize),
            retained: &cols,
            ownership: CarryTableOwnership::Borrowed,
        },
        &mut next_block,
    );

    assert_eq!(first, CarriedInput::Block(CarriedBlock::from(0_u32)));
    assert_eq!(second, first);
    assert_eq!(restricted, CarriedInput::Block(CarriedBlock::from(1_u32)));
    assert_eq!(empty, CarriedInput::Empty);
    assert_eq!(batch.as_carry_tables().len(), 2_usize);
    assert!(
        batch
            .as_carry_tables()
            .map(|carried| (u32::from(carried.block), carried.retained))
            .eq([(0_u32, cols.as_slice()), (1_u32, cols.as_slice())])
    );

    // A second group sharing the file-wide monotonic block counter receives non-colliding block 2.
    let mut second_group_batch = CarryBatch::<TestStore>::default();
    let table2 = {
        let mut second_writer = buffers.writes().write(&prepared, RowCount::from(1_usize));
        second_writer.row(&[CellWord::from(9_u64)]);
        second_writer.finish()
    };
    let group2_block = second_group_batch.stage_entry(
        StageCarry {
            output: None,
            restriction: CarryRestriction::Restricted,
            table: table2,
            row_count: RowCount::from(1_usize),
            retained: &cols,
            ownership: CarryTableOwnership::Owned,
        },
        &mut next_block,
    );
    assert_eq!(
        group2_block,
        CarriedInput::Block(CarriedBlock::from(2_u32)),
        "carry block numbers must never collide across groups in the same file"
    );
}
