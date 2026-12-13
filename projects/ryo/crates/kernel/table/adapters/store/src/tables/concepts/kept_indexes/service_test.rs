//! Unit tests for lazy per-column index caching, `IndexSpare` reuse, and population materialization.

use super::service::IndexService;
use crate::column_pool::service::ColumnPoolService;
use crate::tables::concepts::kept_indexes::interface::IndexRows as _;
use crate::tables::concepts::kept_indexes::interface::Indexes as _;
use crate::tables::concepts::worker_reader::interface::TableView as _;
use crate::tables::concepts::worker_room::types::WorkerRoom;
use crate::tables::concepts::worker_table::types::TableStorage;
use crate::tables::types::StorePoint;
use crate::tables::types_test::{test_node, test_shape};
use instrumentation::{Instruments, MeasurementCount, Off, OutcomeName, PointName};
use ryo_table::{
    CellKind, CellWord, ColumnNumber, Count, IndexKey, PackTables as _, PackedColumn, RowCount,
    RowNumber, StoreFactory as _, TableColumns as _, TableFill as _, TableRead as _,
    TableWrite as _, Tables as _, WorkerShare,
};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

/// Local instruments recorder counting enters per point name.
#[derive(Clone, Default)]
struct PointCounter {
    /// Enter counts keyed by `PointName`.
    counts: Arc<Mutex<HashMap<PointName, usize>>>,
}

impl PointCounter {
    /// Returns how many times `point` was entered.
    fn enters(&self, point: StorePoint) -> usize {
        let name: PointName = point.into();
        self.counts
            .lock()
            .expect("lock counts")
            .get(&name)
            .copied()
            .unwrap_or(0)
    }
}

impl Instruments for PointCounter {
    type Start = ();

    fn enter(&self, point: PointName) -> Self::Start {
        *self
            .counts
            .lock()
            .expect("lock counts")
            .entry(point)
            .or_default() += 1;
    }

    fn leave(&self, _start: Self::Start, _counts: &[MeasurementCount]) {}

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

#[test]
fn an_index_is_built_once_per_column_and_kept() {
    let kit = PointCounter::default();
    let stores = crate::tables::types_test::worker_builder::stores(
        ColumnPoolService::new(kit.clone()),
        kit.clone(),
    );
    let mut store = stores.worker(WorkerShare(Count::from(1)));
    let shape = test_shape(&[("k", CellKind::Number), ("v", CellKind::Number)]);
    let prepared = store.prepare(&shape);

    let mut writer = store.write(&prepared, RowCount::from(4));
    writer.row(&[CellWord::from(10_u64), CellWord::from(1_u64)]);
    writer.row(&[CellWord::from(20_u64), CellWord::from(2_u64)]);
    writer.row(&[CellWord::from(10_u64), CellWord::from(3_u64)]);
    writer.row(&[CellWord::from(30_u64), CellWord::from(4_u64)]);
    let table = writer.finish();

    let reader = store.read(&table);
    let first_hit = reader.rows_of(ColumnNumber::from(0), CellWord::from(10_u64));
    assert_eq!(first_hit.0, &[RowNumber::from(0), RowNumber::from(2)]);
    assert_eq!(kit.enters(StorePoint::ReaderIndex), 1);

    // Second rows_of borrows the exact same backing slice; matching reuses the same index.
    let second_hit = reader.rows_of(ColumnNumber::from(0), CellWord::from(10_u64));
    assert_eq!(first_hit.0.as_ptr(), second_hit.0.as_ptr());
    let mut matched = Vec::new();
    reader.matching(ColumnNumber::from(0), CellWord::from(10_u64), &mut matched);
    assert_eq!(matched, vec![RowNumber::from(0), RowNumber::from(2)]);
    assert_eq!(kit.enters(StorePoint::ReaderIndex), 1);

    // Clone of the table reads the exact same built index without rebuilding.
    let cloned = table.clone();
    let cloned_reader = store.read(&cloned);
    let clone_hit = cloned_reader.rows_of(ColumnNumber::from(0), CellWord::from(10_u64));
    assert_eq!(clone_hit.0.as_ptr(), first_hit.0.as_ptr());
    assert_eq!(kit.enters(StorePoint::ReaderIndex), 1);

    // Dropping both handles returns the index buffers to WorkerRoom::index_spare.
    store.release(cloned);
    store.release(table);
    let index_service = IndexService::new(Rc::new(WorkerRoom::default()), Off);
    let kept_direct = index_service.new_kept(Count::from(1));
    let direct_index = index_service
        .get_or_build(&kept_direct, ColumnNumber::from(0), || {
            [IndexKey::from(5_u64), IndexKey::from(7_u64)].into_iter()
        })
        .expect("built index");
    assert_eq!(
        direct_index.rows_for(CellWord::from(7_u64)).0,
        &[RowNumber::from(1)]
    );

    // Inspect private translation cache on a filled Node table: unprobed empty, installed once at threshold.
    let node_shape = test_shape(&[("n", CellKind::Node)]);
    let node_prep = store.prepare(&node_shape);
    let mut filler = store.write_filled(&node_prep);
    filler.column((0_u64..8).map(|row| test_node(2, row)).collect());
    let validated = match store.filled(filler) {
        Ok(slot) => slot,
        Err(error) => panic!("filled failed: {error:?}"),
    };
    let bound = store.bound(&validated);
    if let Some(inner) = bound.inner()
        && let TableStorage::Filled(filled) = &inner.storage
    {
        assert!(filled.cache.cells[0].get().is_none());
    }
    let _first_col = store.read(&bound).column(ColumnNumber::from(0));
    assert_eq!(kit.enters(StorePoint::ReaderTranslate), 0);
    let _second_col = store.read(&bound).column(ColumnNumber::from(0));
    assert_eq!(kit.enters(StorePoint::ReaderTranslate), 1);
    let _third_col = store.read(&bound).column(ColumnNumber::from(0));
    assert_eq!(kit.enters(StorePoint::ReaderTranslate), 1);

    // Population column() and cell() decode in place without materializing; whole-table rows_of() materializes once and reuses it.
    let packed = match store.pack(&bound, CellWord::from(2_u64), [PackedColumn::Original]) {
        Ok(block) => block,
        Err(error) => panic!("pack failed: {error:?}"),
    };
    let pop = match store.population(&node_prep, &[&packed]) {
        Ok(assembled) => assembled,
        Err(error) => panic!("population failed: {error:?}"),
    };
    assert_eq!(kit.enters(StorePoint::PopulationFull), 0);
    let _c1 = store.read(&pop).column(ColumnNumber::from(0));
    assert_eq!(kit.enters(StorePoint::PopulationFull), 0);
    let _r1 = store
        .read(&pop)
        .rows_of(ColumnNumber::from(0), test_node(2, 0));
    assert_eq!(kit.enters(StorePoint::PopulationFull), 1);
    let _r2 = store
        .read(&pop)
        .rows_of(ColumnNumber::from(0), test_node(2, 1));
    assert_eq!(kit.enters(StorePoint::PopulationFull), 1);
}
