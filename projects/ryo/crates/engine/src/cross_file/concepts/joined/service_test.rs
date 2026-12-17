//! Unit tests for `PlanInputs`, `Resources`, `RenderRows`, and inventory table synthesis.
use super::interface::JoinedServicePort;
use super::service;
use super::service::{checked_file_id, map_collected_cell};
use super::types::{InventoryPresence, PhaseInputs, PhaseRender, PhaseResources, ShardPaths};
use crate::cross_file::concepts::population::types::CollectedPopulation;
use crate::cross_file::constants::NULL_WORD;
use crate::scan::service_test::fake_store::Store;
use instrumentation::Off;
use rustc_hash::FxHashMap;
use ryo_language::author::types::FilePath;
use ryo_operators::PlanInputs as _;
use ryo_operators::RenderRows as _;
use ryo_operators::Resources as _;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::operator_catalog::errors::RenderContext;
use ryo_operators::render_rows::types::RenderOutcome;
use ryo_operators::render_rows::types::RenderRequest;
use ryo_operators::run::types::FileBuffers;
use ryo_operators::run::types::RunPhase;
use ryo_operators::worker_write::interface::WorkerWriteServicePort as _;
use ryo_relations::CatalogService;
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextId};
use ryo_table::pack_tables::interface::PackTablesServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::errors::TableError;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{
    CellKind, CellWord, ColumnName, Count, Half, PackedColumn, Position, RowCount, RowNumber,
    ShapeColumn,
};
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use ryo_tree::trees::interface::TreesServicePort as _;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

type TestStore = Store;

#[test]
fn phase_inputs_reports_after_last_file_and_phase_render_reports_unsupported() {
    let facts = FxHashMap::default();
    let hosted = FxHashMap::default();
    let frontiers = FxHashMap::default();
    let empty_tree = crate::scan::service_test::fake_store::trees(Off).empty();
    let admitted = [CellWord::from(0_u64)];
    let inputs = PhaseInputs::<TestStore, _> {
        reader: TreeReadServicePort::lookup(&empty_tree),
        admitted: &admitted,
        facts: &facts,
        hosted: &hosted,
        frontiers: &frontiers,
        empty_tree: empty_tree.as_ref(),
    };
    assert!(
        matches!(inputs.phase(), RunPhase::AfterLastFile(subjects) if subjects.0.len() == 1_usize)
    );

    let mut dict =
        crate::cross_file::service_test::dictionaries(Off).layer(&FrozenDictionary::default());
    let paths = [
        FilePath::from(String::new()),
        FilePath::from("a.txt".to_owned()),
    ];
    let mut resources = PhaseResources {
        dictionaries: &crate::cross_file::service_test::dictionaries(Off),
        symbols: &mut dict,
        base_paths: &paths,
        extra_paths: &[],
        absent: TextId::from(5_u32),
    };
    // Empty path at a valid slot is valid for capture_path.
    let _ok = resources
        .capture_path(CellWord::from(0_u64))
        .expect("empty path at valid slot is ok");
    assert_eq!(
        resources.capture_path(CellWord::from(99_u64)).err(),
        Some(OperatorFault::UnboundCaptureFile)
    );
    assert_eq!(resources.absent_word(), TextId::from(5_u32));

    let mut renderer: PhaseRender = resources.renderer();
    let ctx = RenderContext::from("expr".to_owned());
    let reqs = [
        RenderRequest {
            node: Position::from(0_u32),
            context: &ctx,
        },
        RenderRequest {
            node: Position::from(1_u32),
            context: &ctx,
        },
    ];
    let mut outcomes = Vec::new();
    renderer
        .render(reqs.into_iter(), |outcome| {
            outcomes.push(outcome);
            Ok(())
        })
        .expect("render succeeds");
    assert_eq!(outcomes.len(), 2_usize);
    assert!(matches!(outcomes[0], RenderOutcome::Unsupported(_)));
    assert!(matches!(outcomes[1], RenderOutcome::Unsupported(_)));
}

#[test]
fn build_inventory_table_excludes_absent_and_refuses_all_excluded() {
    let factory = Store::default();
    let mut buffers = FileBuffers::from(factory.worker(WorkerShare(Count::from(1_usize))));
    let mut missing = BTreeSet::new();
    let _ins = missing.insert(FileId::from(1_u32));

    let admitted = [
        FileId::from(0_u32),
        FileId::from(1_u32),
        FileId::from(2_u32),
    ];
    let table = service::build_inventory_table(
        &admitted,
        &missing,
        InventoryPresence::NonEmpty,
        &mut buffers,
    )
    .expect("ok");
    {
        let reader = buffers.as_ref().read(&table);
        assert_eq!(usize::from(reader.rows()), 2_usize);
        assert_eq!(
            reader.cell(RowNumber::from(0_u32), ColumnNumber::from(0_u32)),
            CellWord::from(0_u64)
        );
        assert_eq!(
            reader.cell(RowNumber::from(1_u32), ColumnNumber::from(0_u32)),
            CellWord::from(2_u64)
        );
    }
    buffers.writes().release(table);

    let err = service::build_inventory_table(
        &[],
        &BTreeSet::new(),
        InventoryPresence::NonEmpty,
        &mut buffers,
    )
    .expect_err("must refuse");
    assert!(err.to_string().contains("all file partitions excluded"));
}

#[test]
fn out_of_range_cells_map_to_null_and_file_count_overflow_is_refused() {
    let file_map = [Half::from(10_u32)];
    let word_map = [Half::from(20_u32)];
    let null = CellWord::from(NULL_WORD);

    assert_eq!(
        map_collected_cell(CellKind::File, CellWord::from(0_u64), &file_map, &word_map),
        CellWord::from(10_u64)
    );
    assert_eq!(
        map_collected_cell(CellKind::File, CellWord::from(99_u64), &file_map, &word_map),
        null
    );
    assert_eq!(
        map_collected_cell(
            CellKind::Symbol,
            CellWord::from(99_u64),
            &file_map,
            &word_map
        ),
        null
    );
    assert_eq!(
        map_collected_cell(
            CellKind::Node,
            CellWord::from((99_u64 << 32_u32) | 7_u64),
            &file_map,
            &word_map
        ),
        null
    );

    let max_u32 = usize::try_from(u32::MAX).expect("64-bit platform");
    assert_eq!(
        checked_file_id(Count::from(max_u32)),
        Ok(FileId::from(u32::MAX))
    );
    assert_eq!(
        checked_file_id(Count::from(max_u32.saturating_add(1_usize))),
        Err(TableError::TooManyRows)
    );
}

#[test]
fn materialization_maps_inventory_paths_to_the_workers_file_numbers() {
    let service = super::factory::new(
        Arc::new(CatalogService),
        crate::cross_file::service_test::dictionaries(Off),
        Off,
    );
    check(&service);
}

fn check(service: &impl JoinedServicePort) {
    let mut store = Store::default().worker(WorkerShare(Count::from(1_usize)));
    let shape = Shape::from(vec![ShapeColumn {
        name: ColumnName::from("path".to_owned()),
        kind: CellKind::File,
    }]);
    let prep = store.prepare(&shape);
    let mut writer = store.write(&prep, RowCount::from(3_usize));
    for number in [0_u64, 1_u64, 99_u64] {
        writer.row(&[CellWord::from(number)]);
    }
    let table = writer.finish();
    let packed = store
        .pack(&table, CellWord::from(0_u64), [PackedColumn::Original])
        .expect("pack inventory");
    store.release(table);
    let mut buffers = FileBuffers::from(store);
    let existing = FilePath::from("existing".to_owned());
    let extra = FilePath::from("additional".to_owned());
    let collected = CollectedPopulation {
        tables: BTreeMap::new(),
        paths: vec![extra.clone(), existing.clone()],
        words: FrozenDictionary::default(),
        partials: Vec::new(),
        refused: Vec::new(),
        consulted: Vec::new(),
        observed: Vec::new(),
    };
    let mut inverse = FxHashMap::default();
    let _previous = inverse.insert(existing.clone(), FileId::from(0_u32));
    let base = [existing];
    let mut paths = ShardPaths::borrowing(&base, &inverse);
    let mut words =
        crate::cross_file::service_test::dictionaries(Off).layer(&FrozenDictionary::default());
    let result = service
        .materialize_project_table(
            Relation::FilesystemFile,
            &collected,
            &packed,
            &mut paths,
            &mut words,
            &mut buffers,
        )
        .expect("map existing and unlisted files");
    let reader = buffers.as_ref().read(&result);
    assert_eq!(reader.rows(), RowCount::from(3_usize));
    assert_eq!(
        reader.cell(RowNumber::from(0_u32), ColumnNumber::from(0_u32)),
        CellWord::from(1_u64)
    );
    assert_eq!(
        reader.cell(RowNumber::from(1_u32), ColumnNumber::from(0_u32)),
        CellWord::from(0_u64)
    );
    assert_eq!(
        reader.cell(RowNumber::from(2_u32), ColumnNumber::from(0_u32)),
        CellWord::from(NULL_WORD)
    );
    assert_eq!(
        (&paths).into_iter().collect::<Vec<_>>(),
        vec![&base[0], &extra]
    );
}
