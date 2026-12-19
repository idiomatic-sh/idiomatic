//! Unit tests for lazy per-column index caching, `IndexSpare` reuse, and population materialization.
use super::interface::KeptIndexesServicePort;
use super::types::KeptIndexes;
use crate::tables::concepts::worker_table::types::TableStorage;
use crate::tables::types::StorePoint;
use crate::tables::types_test;
use instrumentation::{Instruments, MeasurementCount, Off, OutcomeName, PointName};
use ryo_table::fill_writer::interface::FillWriterServicePort as _;
use ryo_table::pack_tables::interface::PackTablesServicePort as _;
use ryo_table::row_lookup::interface::FilePostingsServicePort;
use ryo_table::row_lookup::interface::RowLookupServicePort;
use ryo_table::row_lookup::types::{ColumnIndex, IndexKey, IndexSpare};
use ryo_table::table::interface::TableServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{
    CellKind, CellWord, Count, MatchedRows, PackedColumn, RowCount, RowNumber,
};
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
    let stores = types_test::stores(types_test::pool::new(kit.clone()), kit.clone());
    let mut store = stores.worker(WorkerShare(Count::from(1)));
    let shape = types_test::test_shape(&[("k", CellKind::Number), ("v", CellKind::Number)]);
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
    let index_service = types_test::indexes();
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
    let node_shape = types_test::test_shape(&[("n", CellKind::Node)]);
    let node_prep = store.prepare(&node_shape);
    let mut filler = store.write_filled(&node_prep);
    filler.column(
        (0_u64..8)
            .map(|row| types_test::test_node(2, row))
            .collect(),
    );
    let validated = match filler.filled() {
        Ok(slot) => slot,
        Err(error) => panic!("filled failed: {error:?}"),
    };
    let bound = store.bound(&validated);
    if let Some(inner) = bound.inner_rc()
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
        .rows_of(ColumnNumber::from(0), types_test::test_node(2, 0));
    assert_eq!(kit.enters(StorePoint::PopulationFull), 1);
    let _r2 = store
        .read(&pop)
        .rows_of(ColumnNumber::from(0), types_test::test_node(2, 1));
    assert_eq!(kit.enters(StorePoint::PopulationFull), 1);
}

#[test]
fn cached_postings_are_released_for_reuse() {
    let lookup = types_test::table().row_lookup();
    check(&super::factory::new(
        lookup,
        WorkerShare(Count::from(1)),
        Off,
    ));
}

#[test]
fn share_scaled_kept_indexes_bypass_spare_for_outliers_and_bound_retained_cells() {
    let services = types_test::table();
    let builds = Arc::new(Mutex::new(0_usize));
    let returns = Arc::new(Mutex::new(Vec::new()));
    let lookup = ObservedLookup {
        lookup: services.row_lookup(),
        builds: Arc::clone(&builds),
        returns: Arc::clone(&returns),
    };
    // 64 workers -> max_spare_rows = 4_096, max_retained_cells = 16_384.
    let indexes = super::factory::new(lookup, WorkerShare(Count::from(64)), Off);

    // Outlier table (4_200 > 4_096) builds transiently (not through persistent lookup.build)
    // and is dropped directly on recycle (not returned via give_back).
    let mut outlier = indexes.new_kept(Count::from(1));
    let built = indexes
        .get_or_build(
            &outlier,
            ColumnNumber::from(0),
            (0_u32..4_200).map(|val| IndexKey::from(u64::from(val))),
        )
        .expect("outlier index built");
    assert_eq!(
        indexes.rows_for(built, CellWord::from(123_u64)).0,
        &[RowNumber::from(123)]
    );
    assert_eq!(*builds.lock().expect("builds"), 0);
    indexes.recycle(&mut outlier);
    assert!(returns.lock().expect("returns").is_empty());

    // Cumulative retention cap: building 6 simultaneous 3_000-row tables (each <= 4_096 rows,
    // ~6_000 cells each when dense) and dropping them all must stop calling give_back once
    // retained cells reach the 64-worker ceiling (16_384).
    let mut batch: Vec<KeptIndexes> = Vec::new();
    for _ in 0_usize..6_usize {
        let kept = indexes.new_kept(Count::from(1));
        let _idx = indexes
            .get_or_build(
                &kept,
                ColumnNumber::from(0),
                (0_u32..3_000).map(|val| IndexKey::from(u64::from(val))),
            )
            .expect("small index built");
        batch.push(kept);
    }
    assert_eq!(*builds.lock().expect("builds"), 6);
    for mut kept in batch {
        indexes.recycle(&mut kept);
    }
    let history = returns.lock().expect("returns").clone();
    assert!(
        !history.is_empty() && history.len() < 6,
        "expected share-scaled retention ceiling to accept early returns and drop excess, got {history:?}"
    );
}

fn check(service: &impl KeptIndexesServicePort) {
    let mut kept = service.new_kept(2.into());
    let recycled = KeptIndexes {
        slots: vec![std::cell::OnceCell::new(), std::cell::OnceCell::new()],
    };
    assert_eq!(service.new_kept(2.into()), recycled);
    let keys = [5_u64, 7, 5].map(IndexKey::from);
    assert_eq!(
        service.get_or_build(&kept, 2.into(), keys.into_iter()),
        Err(2.into())
    );
    let expected = types_test::table().row_lookup().build(keys.into_iter());
    assert_eq!(
        service.get_or_build(&kept, 1.into(), keys.into_iter()),
        Ok(&expected)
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

/// Run the real worker lookup, observing retained capacity after each release.
#[derive(Clone)]
struct ObservedLookup<L> {
    /// Selected worker's posting service.
    lookup: L,
    /// Number of indexes built by this particular worker.
    builds: Arc<Mutex<usize>>,
    /// Budgets after each call on the worker.
    returns: Arc<Mutex<Vec<Count>>>,
}

impl<L: RowLookupServicePort> RowLookupServicePort for ObservedLookup<L> {
    fn build(&mut self, keys: impl ExactSizeIterator<Item = IndexKey>) -> ColumnIndex {
        *self.builds.lock().expect("build count") += 1;
        self.lookup.build(keys)
    }
    type File<'a>
        = ObservedFile<'a, L>
    where
        Self: 'a;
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
    let open = |returns, builds| {
        let services = types_test::table();
        let lookup = ObservedLookup {
            lookup: services.clone().row_lookup(),
            builds,
            returns,
        };
        types_test::graph::bind(
            types_test::pool::new(Off),
            services.clone().row_key(),
            lookup,
            services,
            Off,
        )
        .worker(WorkerShare(1.into()))
    };
    let returns = Arc::new(Mutex::new(Vec::new()));
    let other_returns = Arc::new(Mutex::new(Vec::new()));
    let builds = Arc::new(Mutex::new(0));
    let other_builds = Arc::new(Mutex::new(0));
    let mut worker = open(Arc::clone(&returns), Arc::clone(&builds));
    let other = open(Arc::clone(&other_returns), Arc::clone(&other_builds));
    let shape = worker.prepare(&types_test::test_shape(&[("k", CellKind::Number)]));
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
        // Publication through a different store still belongs to the filling worker.
        let before = *builds.lock().expect("build count");
        let bound = other.bound(&slot);
        assert_eq!(other.read(&bound).rows_of(0.into(), 1.into()).0, expected);
        assert_eq!(*builds.lock().expect("build count"), before + 1);
        assert_eq!(*other_builds.lock().expect("other build count"), 0);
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
        assert_eq!(*other_returns.lock().expect("other return history"), []);
    }
}

/// Delegate each file session to the selected lookup.
struct ObservedFile<'a, L: RowLookupServicePort + 'a>(L::File<'a>);
impl<'a, L: RowLookupServicePort> From<(&'a ObservedLookup<L>, &'a mut IndexSpare)>
    for ObservedFile<'a, L>
{
    fn from((lookup, spare): (&'a ObservedLookup<L>, &'a mut IndexSpare)) -> Self {
        Self(L::File::from((&lookup.lookup, spare)))
    }
}
impl<L: RowLookupServicePort> FilePostingsServicePort for ObservedFile<'_, L> {
    fn build(&mut self, keys: impl ExactSizeIterator<Item = IndexKey>) -> ColumnIndex {
        self.0.build(keys)
    }
    fn give_back(&mut self, index: ColumnIndex) -> Count {
        self.0.give_back(index)
    }
}
