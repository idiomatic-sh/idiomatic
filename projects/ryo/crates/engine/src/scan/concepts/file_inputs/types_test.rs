//! Unit tests for `WordSlice` and `FileFactCache`.
use super::interface::CacheResetServicePort as _;
use super::interface::FileInputsServicePort as _;
use super::types::{FileFactCache, LazyFillState, RelationSlot, WordSlice};
use crate::scan::service_test;
use crate::scan::service_test::fake_store::Store;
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
    let mut buffers = service_test::runner(factory.worker(WorkerShare(Count::from(1_usize))), Off);
    let mut cache =
        FileFactCache::<TestStore>::from(Count::from(service_test::catalog(Off).all().len()));
    assert_eq!(LazyFillState::from(&cache), LazyFillState::Clean);
    let prepared = buffers.writes().prepare(&Shape::from(Vec::new()));
    let empty = buffers
        .writes()
        .write(&prepared, RowCount::from(0_usize))
        .finish();
    let _set = cache
        .as_ref()
        .get(usize::from(Count::from(0_usize)))
        .expect("slot 0")
        .set(RelationSlot::Absent(empty));
    super::service_test::catalog_fixture()
        .record_lazy_failure(&cache, service_test::catalog(Off).all()[0]);
    assert_eq!(LazyFillState::from(&cache), LazyFillState::Failed);
    super::service_test::reset(
        &super::service_test::catalog_fixture(),
        &mut buffers.writes(),
    )
    .release_all(&mut cache);
    assert_eq!(LazyFillState::from(&cache), LazyFillState::Clean);
    assert!(
        cache
            .as_ref()
            .get(usize::from(Count::from(0_usize)))
            .expect("slot 0")
            .get()
            .is_none()
    );
}
