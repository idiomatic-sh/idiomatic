//! Unit tests for lazy per-column index caching, `IndexSpare` reuse, and population materialization.

use crate::tables::concepts::worker_table::types::TableStorage;
use crate::tables::types::StorePoint;
use crate::tables::types_test::{test_node, test_shape};
use instrumentation::{Instruments, MeasurementCount, OutcomeName, PointName};
use ryo_table::pack_tables::interface::PackTablesServicePort as _;
use ryo_table::row_lookup::types::IndexKey;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::Count;
use ryo_table::table::types::PackedColumn;
use ryo_table::table::types::RowCount;
use ryo_table::table::types::RowNumber;
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use ryo_table::table_fill::interface::TableFillServicePort as _;
use ryo_table::table_read::interface::TableReadServicePort as _;
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use std::collections::HashMap;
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
    let stores = crate::tables::types_test::stores(
        crate::tables::types_test::pool::new(kit.clone()),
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

    // Dropping both handles returns the index buffers to the worker lookup.
    store.release(cloned);
    store.release(table);
    let index_service = crate::tables::types_test::indexes();
    let kept_direct = index_service.new_kept(Count::from(1));
    let direct_index = index_service
        .get_or_build(&kept_direct, ColumnNumber::from(0), {
            [IndexKey::from(5_u64), IndexKey::from(7_u64)].into_iter()
        })
        .expect("built index");
    assert_eq!(
        index_service
            .rows_for(direct_index, CellWord::from(7_u64))
            .0,
        &[RowNumber::from(1)]
    );

    // Inspect private translation cache on a filled Node table: unprobed empty, installed once at threshold.
    let node_shape = test_shape(&[("n", CellKind::Node)]);
    let node_prep = store.prepare(&node_shape);
    let mut filler = store.write_filled(&node_prep);
    filler.column((0_u64..8).map(|row| test_node(2, row)).collect());
    let validated = match filler.filled() {
        Ok(slot) => slot,
        Err(error) => panic!("filled failed: {error:?}"),
    };
    let bound = store.bound(&validated);
    if let Some(inner) = bound.inner.as_deref()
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

use crate::tables::concepts::kept_indexes::interface::KeptIndexesServicePort as _;

use ryo_table::fill_writer::interface::FillWriterServicePort as _;

#[test]
fn cached_postings_are_released_for_reuse() {
    use ryo_table::table::interface::TableServicePort as _;
    let lookup = crate::tables::types_test::table().row_lookup();
    check(&super::factory::new(
        std::cell::RefCell::new(lookup),
        instrumentation::Off,
    ));
}

fn check(service: &impl super::interface::KeptIndexesServicePort) {
    use ryo_table::row_lookup::interface::RowLookupServicePort as _;
    use ryo_table::table::interface::TableServicePort as _;
    let mut kept = service.new_kept(2.into());
    let recycled = super::types::KeptIndexes {
        slots: vec![std::cell::OnceCell::new(), std::cell::OnceCell::new()],
    };
    assert_eq!(service.new_kept(2.into()), recycled);
    let keys = [5_u64, 7, 5].map(IndexKey::from);
    assert_eq!(
        service.get_or_build(&kept, 2.into(), keys.into_iter()),
        None
    );
    let expected = crate::tables::types_test::table()
        .row_lookup()
        .build(keys.into_iter());
    assert_eq!(
        service.get_or_build(&kept, 1.into(), keys.into_iter()),
        Some(&expected)
    );
    let index = service
        .get_or_build(&kept, 1.into(), keys.into_iter())
        .expect("second column");
    assert_eq!(
        service.rows_for(index, 5_u64.into()),
        MatchedRows(&[RowNumber::from(0), RowNumber::from(2)])
    );
    assert_ne!(kept, recycled);
    service.recycle(&mut kept);
    assert_eq!(kept, recycled);
}

use ryo_table::row_lookup::{
    interface::RowLookupServicePort,
    types::{ColumnIndex, IndexSpare},
};
use ryo_table::table::types::MatchedRows;

/// Run the real worker lookup, observing retained capacity after each release.
#[derive(Clone)]
struct ObservedLookup<L> {
    /// Selected worker's posting service.
    lookup: L,
    /// Budgets after each call on the worker.
    returns: Arc<Mutex<Vec<Count>>>,
}

impl<L: RowLookupServicePort> RowLookupServicePort for ObservedLookup<L> {
    fn build(&mut self, keys: impl ExactSizeIterator<Item = IndexKey>) -> ColumnIndex {
        self.lookup.build(keys)
    }
    fn build_in(
        &self,
        buffers: &mut IndexSpare,
        keys: impl ExactSizeIterator<Item = IndexKey>,
    ) -> ColumnIndex {
        self.lookup.build_in(buffers, keys)
    }
    fn recycle_in(&self, buffers: &mut IndexSpare, index: ColumnIndex) -> Count {
        self.lookup.recycle_in(buffers, index)
    }
    fn get<'a>(&self, index: &'a ColumnIndex, key: IndexKey) -> MatchedRows<'a> {
        self.lookup.get(index, key)
    }
    fn give_back(&mut self, index: ColumnIndex) -> Count {
        let cells = self.lookup.give_back(index);
        self.returns.lock().expect("return history").push(cells);
        cells
    }
    fn key_of(&self, cells: impl Iterator<Item = CellWord>) -> IndexKey {
        self.lookup.key_of(cells)
    }
}

#[test]
fn each_storage_owner_returns_its_postings_once_on_final_release() {
    use instrumentation::Off;
    use ryo_table::table::interface::TableServicePort as _;
    let services = crate::tables::types_test::table();
    let returns = Arc::new(Mutex::new(Vec::new()));
    let lookup = ObservedLookup {
        lookup: services.clone().row_lookup(),
        returns: Arc::clone(&returns),
    };
    let factory = crate::factory::new(
        crate::tables::types_test::pool::new(Off),
        services.clone().row_key(),
        lookup,
        services,
        Off,
    );
    let mut worker = factory.worker(WorkerShare(1.into()));
    let shape = worker.prepare(&test_shape(&[("k", CellKind::Number)]));
    let keys = [1_u64, 2, 1, 3].map(CellWord::from);
    let expected = [RowNumber::from(0), RowNumber::from(2)];
    let history = || returns.lock().expect("return history").clone();

    let mut writer = worker.write(&shape, 4.into());
    for key in keys {
        writer.row(&[key]);
    }
    let table = writer.finish();
    assert_eq!(worker.read(&table).rows_of(0.into(), 1.into()).0, expected);
    let packed = worker
        .pack(&table, 0.into(), [PackedColumn::Original])
        .expect("pack");
    worker.release(table.clone());
    assert_eq!(history(), []);
    worker.release(table);
    let [retained] = history()[..] else {
        panic!("one owned posting return")
    };
    assert!(usize::from(retained) >= keys.len());

    let population = worker.population(&shape, &[&packed]).expect("population");
    assert_eq!(
        worker.read(&population).rows_of(0.into(), 1.into()).0,
        expected
    );
    drop(population);
    assert_eq!(history(), [retained; 2]);

    for slot_last in [false, true] {
        let mut filler = worker.write_filled(&shape);
        filler.column(keys.to_vec());
        let slot = filler.filled().expect("valid fill");
        let bound = worker.bound(&slot);
        assert_eq!(worker.read(&bound).rows_of(0.into(), 1.into()).0, expected);
        let prior = history();
        if slot_last {
            drop(bound);
            assert_eq!(history(), prior);
            drop(slot);
        } else {
            drop(slot);
            assert_eq!(history(), prior);
            drop(bound);
        }
        assert_eq!(history(), vec![retained; prior.len() + 1]);
    }
}
