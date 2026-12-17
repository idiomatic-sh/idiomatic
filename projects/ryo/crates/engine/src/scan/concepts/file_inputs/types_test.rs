//! Unit tests for `WordSlice` and `FileFactCache`.
use super::interface::{CacheResetServicePort as _, CacheServicePort as _};
use super::types::{FileFactCache, LazyFillState, RelationSlot, WordSlice};
use crate::scan::service_test::fake_store::Store;
use crate::scan::service_test::{catalog, runner};
use instrumentation::Off;
use ryo_operators::worker_frame::interface::WorkerFrameServicePort as _;
use ryo_operators::worker_write::interface::WorkerWriteServicePort as _;
use ryo_relations::catalog::interface::CatalogServicePort as _;
use ryo_symbols::lookup::types::TextId;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellWord, Count, RowCount};
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::tables::types::WorkerShare;

#[test]
fn word_slice_and_fact_cache_lifecycle() {
    type TestStore = Store;
    let slice = WordSlice::from_iter([TextId::from(3_u32), TextId::from(9_u32)]);
    assert_eq!(
        slice.as_ref(),
        &[CellWord::from(3_u64), CellWord::from(9_u64)]
    );

    let factory = Store::default();
    let mut buffers = runner(factory.worker(WorkerShare(Count::from(1_usize))), Off);
    let mut cache = FileFactCache::<TestStore>::from(Count::from(catalog(Off).all().len()));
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
    cache.record_lazy_failure(catalog(Off).all()[0]);
    assert_eq!(cache.lazy_state(), LazyFillState::Failed);
    super::service_test::reset(
        &super::service_test::catalog_fixture(),
        &mut buffers.writes(),
    )
    .release_all(&mut cache);
    assert_eq!(cache.lazy_state(), LazyFillState::Clean);
    assert!(
        cache
            .slot(Count::from(0_usize))
            .expect("slot 0")
            .get()
            .is_none()
    );
}
