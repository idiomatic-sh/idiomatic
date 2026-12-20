//! Unit tests for `PlanInputs`, `Resources`, `RenderRows`, and inventory table synthesis.
use super::interface::JoinedServicePort;
use super::interface::JoinedSessionServicePort as _;
use super::types::MappedCell;
use super::types::{InventoryPresence, PhaseInputs, PhaseResources, ShardPaths};
use crate::cross_file::constants::NULL_WORD;
use crate::cross_file::types::CollectedPopulation;
use crate::scan::service_test::fake_store::Store;
use instrumentation::Off;
use rustc_hash::FxHashMap;
use ryo_language::author::types::FilePath;
use ryo_operators::file_resources::interface::FileResourcesServicePort as _;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::operator_catalog::errors::RenderContext;
use ryo_operators::plan_inputs::interface::PlanInputsServicePort as _;
use ryo_operators::prepare::types::{BoundObservationPlace, ObservationBindingId, RuleOrdinal};
use ryo_operators::render_rows::interface::RenderRowsServicePort as _;
use ryo_operators::render_rows::types::RenderOutcome;
use ryo_operators::render_rows::types::RenderRequest;
use ryo_operators::run::types::{HeldRows, RunPhase};
use ryo_operators::worker_frame::interface::WorkerFrameServicePort as _;
use ryo_operators::worker_write::interface::WorkerWriteServicePort as _;
use ryo_tree::tree_read::types::FileColumns;

use ryo_relations::catalog::interface::CatalogServicePort as _;
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextId};
use ryo_table::pack_tables::interface::PackTablesServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;

use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{
    CellKind, CellWord, ColumnName, Count, Half, PackedColumn, Position, RowCount, RowNumber,
    ShapeColumn,
};
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;

use crate::cross_file::concepts::framing::types::MissingFiles;
use ryo_tree::trees::interface::TreesServicePort as _;
use std::collections::BTreeMap;
use std::sync::Arc;

type TestStore = Store;

#[test]
fn phase_inputs_reports_after_last_file_and_phase_render_reports_unsupported() {
    check_inputs(&super::factory::new(
        Arc::new(crate::scan::service_test::catalog(Off)),
        crate::cross_file::service_test::dictionaries(Off),
        Off,
    ));
}
fn check_inputs<J>(service: &J)
where
    J: JoinedServicePort,
{
    let facts = FxHashMap::default();
    let hosted = FxHashMap::default();
    let frontiers = FxHashMap::default();
    let trees = crate::scan::service_test::trees(Off);
    let empty_tree = FileColumns::default();
    let admitted = [CellWord::from(0_u64)];
    let inputs = PhaseInputs::<TestStore, _> {
        reader: trees.lookup(),
        admitted: &admitted,
        facts: &facts,
        hosted: &hosted,
        frontiers: &frontiers,
        empty_tree: &empty_tree,
    };
    let inputs = J::Inputs::from((service, inputs));
    assert!(
        matches!(inputs.phase(), RunPhase::AfterLastFile(subjects) if subjects.0.len() == 1_usize)
    );

    let observation = BoundObservationPlace {
        rule: RuleOrdinal::from(1_u32),
        input: ObservationBindingId::from(7_u32),
    };
    assert!(
        matches!(inputs.observation(observation), HeldRows::Withheld(id) if u32::from(id) == 7_u32)
    );

    let mut dict =
        crate::cross_file::service_test::dictionaries(Off).layer(&FrozenDictionary::default());
    let paths = [
        FilePath::from(String::new()),
        FilePath::from("a.txt".to_owned()),
    ];
    let resources = PhaseResources {
        dictionaries: &crate::cross_file::service_test::dictionaries(Off),
        symbols: &mut dict,
        base_paths: &paths,
        extra_paths: &[],
        absent: TextId::from(5_u32),
    };
    // Empty path at a valid slot is valid for capture_path.
    let mut resources = J::Resources::from((service, resources));
    let _ok = resources
        .capture_path(CellWord::from(0_u64))
        .expect("empty path at valid slot is ok");
    assert_eq!(
        resources.capture_path(CellWord::from(99_u64)).err(),
        Some(OperatorFault::UnboundCaptureFile)
    );
    assert_eq!(resources.absent_word(), TextId::from(5_u32));

    let mut renderer = resources.renderer();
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
    let outcomes = renderer
        .render(reqs.into_iter())
        .collect::<Result<Vec<_>, _>>()
        .expect("render succeeds");
    assert_eq!(outcomes.len(), 2_usize);
    assert!(matches!(outcomes[0], RenderOutcome::Unsupported(_)));
    assert!(matches!(outcomes[1], RenderOutcome::Unsupported(_)));
}

#[test]
fn build_inventory_table_excludes_absent_and_refuses_all_excluded() {
    check_inventory(&super::factory::new(
        Arc::new(crate::scan::service_test::catalog(Off)),
        crate::cross_file::service_test::dictionaries(Off),
        Off,
    ));
}
fn check_inventory<J>(service: &J)
where
    J: JoinedServicePort,
{
    let factory = Store::default();
    let mut buffers =
        crate::scan::service_test::worker(factory.worker(WorkerShare(Count::from(1_usize))));
    let mut missing = MissingFiles::default();
    let _ins = missing.0.insert(FileId::from(1_u32));

    let admitted = [
        FileId::from(0_u32),
        FileId::from(1_u32),
        FileId::from(2_u32),
    ];
    let table = J::Session::<'_, TestStore, _>::from((service, &mut buffers))
        .build_inventory_table(&admitted, &missing, InventoryPresence::NonEmpty)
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

    let err = J::Session::<'_, TestStore, _>::from((service, &mut buffers))
        .build_inventory_table(&[], &MissingFiles::default(), InventoryPresence::NonEmpty)
        .expect_err("must refuse");
    assert!(err.to_string().contains("all file partitions excluded"));
}

#[test]
fn out_of_range_cells_map_to_null() {
    let file_map = [Half::from(10_u32)];
    let word_map = [Half::from(20_u32)];
    let null = CellWord::from(NULL_WORD);

    assert_eq!(
        MappedCell::from((
            CellKind::File,
            CellWord::from(0_u64),
            &file_map[..],
            &word_map[..]
        ))
        .0,
        CellWord::from(10_u64)
    );
    assert_eq!(
        MappedCell::from((
            CellKind::File,
            CellWord::from(99_u64),
            &file_map[..],
            &word_map[..]
        ))
        .0,
        null
    );
    assert_eq!(
        MappedCell::from((
            CellKind::Symbol,
            CellWord::from(99_u64),
            &file_map[..],
            &word_map[..]
        ))
        .0,
        null
    );
    assert_eq!(
        MappedCell::from((
            CellKind::Node,
            CellWord::from((99_u64 << 32_u32) | 7_u64),
            &file_map[..],
            &word_map[..]
        ))
        .0,
        null
    );
}

#[test]
fn materialization_maps_inventory_paths_to_the_workers_file_numbers() {
    let service = super::factory::new(
        Arc::new(crate::scan::service_test::catalog(Off)),
        crate::cross_file::service_test::dictionaries(Off),
        Off,
    );
    check(&service);
}

fn check<J>(service: &J)
where
    J: JoinedServicePort,
{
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
    let mut buffers = crate::scan::service_test::worker(store);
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
    let result = J::Session::<'_, TestStore, _>::from((service, &mut buffers))
        .materialize_project_table(
            Relation::FilesystemFile,
            &collected,
            &packed,
            &mut paths,
            &mut words,
            TextId::from(0_u32),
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

#[test]
fn materialize_project_table_maps_null_symbol_cells_to_program_absent_word() {
    let service = super::factory::new(
        Arc::new(crate::scan::service_test::catalog(Off)),
        crate::cross_file::service_test::dictionaries(Off),
        Off,
    );
    check_null_symbol(&service);
}

fn check_null_symbol<J>(service: &J)
where
    J: JoinedServicePort,
{
    let factory = Store::default();
    let mut store = factory.worker(WorkerShare(Count::from(1_usize)));
    let catalog = crate::scan::service_test::catalog(Off);
    let shape = Shape::from(
        catalog
            .columns(Relation::PackageDependency)
            .iter()
            .map(|&col| ShapeColumn {
                name: ColumnName::from(<&str>::from(catalog.column_name(col)).to_owned()),
                kind: catalog.kind(col),
            })
            .collect::<Vec<_>>(),
    );
    let prepared = store.prepare(&shape);
    let mut writer = store.write(&prepared, RowCount::from(1_usize));
    let width = catalog.columns(Relation::PackageDependency).len();
    let mut row = vec![CellWord::from(NULL_WORD); width];
    row[0] = CellWord::from(0_u64);
    writer.row(&row);
    let table = writer.finish();
    let packed = store
        .pack(
            &table,
            CellWord::from(0_u64),
            std::iter::repeat_with(|| PackedColumn::Original).take(width),
        )
        .expect("pack package dependency");
    store.release(table);
    let mut buffers = crate::scan::service_test::worker(store);
    let source_path = FilePath::from("manifest.cfg".to_owned());
    let collected = CollectedPopulation {
        tables: BTreeMap::new(),
        paths: vec![source_path],
        words: FrozenDictionary::default(),
        partials: Vec::new(),
        refused: Vec::new(),
        consulted: Vec::new(),
        observed: Vec::new(),
    };
    let inverse = FxHashMap::default();
    let mut paths = ShardPaths::borrowing(&[], &inverse);
    let dict_svc = crate::cross_file::service_test::dictionaries(Off);
    let mut words = dict_svc.layer(&FrozenDictionary::default());
    let _first = dict_svc.intern(&mut words, TextBytes::from(&b"hello"[..]));
    let absent = dict_svc.reserve(&mut words, TextBytes::from(&b""[..]));
    let result = J::Session::<'_, TestStore, _>::from((service, &mut buffers))
        .materialize_project_table(
            Relation::PackageDependency,
            &collected,
            &packed,
            &mut paths,
            &mut words,
            absent,
        )
        .expect("materialize package dependency");
    let reader = buffers.as_ref().read(&result);
    assert_eq!(reader.rows(), RowCount::from(1_usize));
    for (col_idx, &kind) in catalog
        .kinds(Relation::PackageDependency)
        .iter()
        .enumerate()
    {
        let cell = reader.cell(
            RowNumber::from(0_u32),
            ColumnNumber::from(u32::try_from(col_idx).unwrap_or(u32::MAX)),
        );
        if kind == CellKind::Symbol {
            assert_eq!(
                cell,
                CellWord::from(u64::from(u32::from(absent))),
                "null symbol cell at column {col_idx} must map to reserved absent word"
            );
        }
    }
}
