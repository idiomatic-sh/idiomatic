//! Unit tests for `WordSlice` and `FileFactCache`.
use super::types::{FileFactCache, LazyFillState, RelationSlot, WordSlice};
use crate::scan::service_test::fake_store::Store;
use ryo_operators::run::types::FileBuffers;
use ryo_operators::worker_write::interface::WorkerWriteServicePort as _;
use ryo_relations::CatalogService;
use ryo_relations::catalog::interface::Catalog as _;
use ryo_symbols::lookup::types::TextId;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellWord, Count, RowCount};
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::tables::types::WorkerShare;

#[test]
fn word_slice_and_fact_cache_lifecycle() {
    type TestStore = Store;
    let slice = WordSlice::from_ids([TextId::from(3_u32), TextId::from(9_u32)]);
    assert_eq!(
        slice.as_slice(),
        &[CellWord::from(3_u64), CellWord::from(9_u64)]
    );

    let factory = Store::default();
    let mut buffers = FileBuffers::from(factory.worker(WorkerShare(Count::from(1_usize))));
    let mut cache = FileFactCache::<TestStore>::new(Count::from(CatalogService.all().len()));
    assert_eq!(cache.lazy_state(), LazyFillState::Clean);
    let prepared = buffers.writes().prepare(&Shape::from(Vec::new()));
    let empty = buffers
        .writes()
        .write(&prepared, RowCount::from(0_usize))
        .finish();
    let _set = cache
        .slot(Count::from(0_usize))
        .expect("slot 0")
        .set(RelationSlot::Absent(empty));
    cache.record_lazy_failure(CatalogService.all()[0]);
    assert_eq!(cache.lazy_state(), LazyFillState::Failed);
    cache.release_all(&mut buffers);
    assert_eq!(cache.lazy_state(), LazyFillState::Clean);
    assert!(
        cache
            .slot(Count::from(0_usize))
            .expect("slot 0")
            .get()
            .is_none()
    );
}
