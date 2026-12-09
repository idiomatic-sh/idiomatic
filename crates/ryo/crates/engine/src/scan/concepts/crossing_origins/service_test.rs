//! Unit tests for `CrossingRegistry` and `CarryBatch`.

use super::service::{
    BatchPopulation, CarryBatch, CarryRestriction, CrossingRegistry, CrossingSlot, table_row_count,
};
use super::types::{CarriedBlock, CarriedInput, CrossingOutput};
use instrumentation::Off;
use ryo_operators::{ColumnSet, PreparedProgram, RuleOrdinal, StepNumber, StepScope, SubjectScope};
use ryo_plan::{BindingNumber, Crossing, CrossingBound, Cut, RuleCut};
use ryo_programs::{BindEntry, BoundCrossing, BoundEmit, BoundRule, RuleReads};
use ryo_store::{ColumnPoolService, Store, Stores};
use ryo_table::{
    CellKind, CellWord, ColumnName, ColumnNumber, Count, RowCount, Shape, ShapeColumn,
    TableWrite as _, WorkerShare,
};
use std::collections::BTreeMap;

#[test]
fn registry_deduplicates_unrestricted_identical_crossings_and_skips_demanded() {
    let binding_a = BindingNumber(Count::from(0_usize));
    let binding_b = BindingNumber(Count::from(1_usize));
    let mut node_map = BTreeMap::new();
    let _old_a = node_map.insert(binding_a, vec![0_u32.into()]);
    let _old_b = node_map.insert(binding_b, vec![0_u32.into()]);
    let step_nodes = ryo_plan::lower::service::step_nodes(node_map);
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
    let bound = ryo_programs::bound_programs(
        PreparedProgram::default(),
        step_nodes,
        Vec::new(),
        vec![
            make_entry(binding_a, vec![shared_crossing.clone(), demanded_crossing]),
            make_entry(binding_b, vec![shared_crossing]),
        ],
    );

    let mut registry = CrossingRegistry::default();
    registry.register_binding(&bound, binding_a);
    registry.register_binding(&bound, binding_b);
    let out_a = registry.output_of(CrossingSlot {
        binding: binding_a,
        index: Count::from(0_usize),
    });
    let out_b = registry.output_of(CrossingSlot {
        binding: binding_b,
        index: Count::from(0_usize),
    });
    assert_eq!(out_a, Some(CrossingOutput(0_u32)));
    assert_eq!(out_a, out_b);
    assert_eq!(
        registry.output_of(CrossingSlot {
            binding: binding_a,
            index: Count::from(1_usize),
        }),
        None
    );
}

#[test]
fn carry_batch_shares_only_unrestricted_registered_outputs() {
    type TestStore = Store<ColumnPoolService<Off>, Off>;
    let factory = Stores::new(ColumnPoolService::new(Off), Off);
    let mut buffers =
        ryo_operators::run::service::open(&factory, WorkerShare(Count::from(1_usize)));
    let shape = Shape::from(vec![ShapeColumn {
        name: ColumnName::from("id".to_owned()),
        kind: CellKind::Number,
    }]);
    let prepared = ryo_operators::run::service::prepare(&mut buffers, &shape);
    let mut writer =
        ryo_operators::run::service::write(&mut buffers, &prepared, RowCount::from(1_usize));
    writer.row(&[CellWord::from(7_u64)]);
    let table = writer.finish();
    let rows = table_row_count(&mut buffers, &table);
    assert_eq!(rows, RowCount::from(1_usize));

    let cols = [ColumnNumber::from(0_u32)];
    let mut batch = CarryBatch::<TestStore>::default();
    let mut next_block = CarriedBlock::from(0_u32);
    assert_eq!(batch.population(), BatchPopulation::Empty);
    let first = batch.stage(
        Some(CrossingOutput(0_u32)),
        CarryRestriction::Unrestricted,
        table.clone(),
        rows,
        &cols,
        &mut next_block,
    );
    let second = batch.stage(
        Some(CrossingOutput(0_u32)),
        CarryRestriction::Unrestricted,
        table.clone(),
        rows,
        &cols,
        &mut next_block,
    );
    let restricted = batch.stage(
        Some(CrossingOutput(0_u32)),
        CarryRestriction::Restricted,
        table.clone(),
        rows,
        &cols,
        &mut next_block,
    );
    let empty = batch.stage(
        None,
        CarryRestriction::Unrestricted,
        table,
        RowCount::from(0_usize),
        &cols,
        &mut next_block,
    );

    assert_eq!(first, CarriedInput::Block(CarriedBlock::from(0_u32)));
    assert_eq!(second, first);
    assert_eq!(restricted, CarriedInput::Block(CarriedBlock::from(1_u32)));
    assert_eq!(empty, CarriedInput::Empty);
    assert_eq!(batch.as_carry_tables().len(), 2_usize);

    // A second group sharing the file-wide monotonic block counter receives non-colliding block 2.
    let mut second_group_batch = CarryBatch::<TestStore>::default();
    let table2 = {
        let mut second_writer =
            ryo_operators::run::service::write(&mut buffers, &prepared, RowCount::from(1_usize));
        second_writer.row(&[CellWord::from(9_u64)]);
        second_writer.finish()
    };
    let group2_block = second_group_batch.stage(
        None,
        CarryRestriction::Restricted,
        table2,
        RowCount::from(1_usize),
        &cols,
        &mut next_block,
    );
    assert_eq!(
        group2_block,
        CarriedInput::Block(CarriedBlock::from(2_u32)),
        "carry block numbers must never collide across groups in the same file"
    );
}
