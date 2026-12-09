//! Unit tests for `WordSlice` and `FileFactCache`.

use super::types::{FileFactCache, LazyFillState, RelationSlot, WordSlice};
use instrumentation::Off;
use ryo_language::FillCompleteness;
use ryo_relations::{Catalog as _, CatalogService};
use ryo_store::{ColumnPoolService, Store, Stores};
use ryo_symbols::TextId;
use ryo_table::{CellWord, Count, WorkerShare};

#[test]
fn word_slice_and_fact_cache_lifecycle() {
    type TestStore = Store<ColumnPoolService<Off>, Off>;
    let slice = WordSlice::from_ids([TextId::from(3_u32), TextId::from(9_u32)]);
    assert_eq!(
        slice.as_slice(),
        &[CellWord::from(3_u64), CellWord::from(9_u64)]
    );

    let factory = Stores::new(ColumnPoolService::new(Off), Off);
    let mut buffers =
        ryo_operators::run::service::open(&factory, WorkerShare(Count::from(1_usize)));
    let mut cache = FileFactCache::<TestStore>::new(
        Count::from(CatalogService.all().len()),
        FillCompleteness::Complete,
    );
    assert_eq!(cache.fill_completeness(), FillCompleteness::Complete);
    assert_eq!(cache.lazy_state(), LazyFillState::Clean);
    let _set = cache
        .slot(Count::from(0_usize))
        .expect("slot 0")
        .set(RelationSlot::Absent);
    cache.mark_lazy_failed();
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
