//! Replay and synthetic growth workloads for `tables`, including `read_keep_and_finish`.

use super::column_pool::{check_operation_count, decode_capture};
use divan::Bencher;
use instrumentation::Instruments;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_store::{ColumnPoolService, Stores};
use ryo_table::{
    CellKind, CellWord, ColumnNumber, Count, PackTables as _, PackedColumn, RowCount, RowNumber,
    Shape, ShapeColumn, StoreFactory as _, StoredRead as _, TableRead as _, TableWrite as _,
    Tables as _, WorkerShare,
};
use std::hint::black_box;

/// Number of parallel worker threads in `read_keep_and_finish` (`tests.tsv:31`).
const BENCH_WORKERS: usize = 2;
/// Number of files processed per worker in `read_keep_and_finish` (`tests.tsv:31`).
const BENCH_FILES: usize = 50;

/// Captured keys and keyed probes from a real build-139 corpus run.
#[derive(serde::Deserialize)]
struct TablesFixture {
    /// Captured index keys and lookup probes.
    index: CapturedTableIndex,
}

/// Keys and expected posting replies captured from the reference engine.
#[derive(serde::Deserialize)]
struct CapturedTableIndex {
    /// Input key words for each row.
    keys: Vec<u64>,
    /// Keyed probes and the exact row ordinals returned by build 139.
    probes: Vec<(u64, Vec<u32>)>,
}

/// Prepared state for `TablesReplay`.
pub(crate) struct TablesPrepared<I> {
    /// Store factory parameterized by the replay's measuring adapter.
    stores: Stores<ColumnPoolService<I>, I>,
    /// Two-column `(file: File, key: Number)` shape.
    shape: Shape,
    /// Captured key words for each row.
    keys: Vec<CellWord>,
    /// Probed key words.
    probes: Vec<CellWord>,
}

/// Output produced by one `TablesReplay` run.
pub(crate) struct TablesObserved {
    /// Total rows read back from the assembled population.
    rows: RowCount,
    /// Matched row lists for each probe in capture order.
    replies: Vec<Vec<RowNumber>>,
    /// Count of distinct sorted keys produced by `Tables::each_key`.
    distinct_keys: usize,
}

/// Expected oracle outputs for `TablesReplay`.
pub(crate) struct TablesExpected {
    /// Expected row count.
    rows: RowCount,
    /// Expected probe row lists.
    replies: Vec<Vec<RowNumber>>,
    /// Expected distinct key count.
    distinct_keys: usize,
}

/// Builds a `(file: File, word: Number)` shape.
fn file_word_shape() -> Shape {
    Shape::from(vec![
        ShapeColumn {
            name: "file".to_owned().into(),
            kind: CellKind::File,
        },
        ShapeColumn {
            name: "word".to_owned().into(),
            kind: CellKind::Number,
        },
    ])
}

/// Replay `Store` write, pack, population assembly, keyed lookup, and distinct keys on corpus captures.
pub(crate) struct TablesReplay;

impl<I: Instruments> ReplayCase<I> for TablesReplay {
    const OPERATION: OperationId = OperationId::new("store.tables.pack_and_probe");
    type Prepared = TablesPrepared<I>;
    type Expected = TablesExpected;
    type Output<'a> = TablesObserved;

    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let fixture: TablesFixture = decode_capture(capture)?;
        check_operation_count(
            capture,
            <Self as ReplayCase<I>>::OPERATION,
            fixture.index.probes.len(),
        )?;
        let keys: Vec<CellWord> = fixture.index.keys.into_iter().map(CellWord::from).collect();
        let mut sorted = keys.clone();
        sorted.sort_unstable();
        sorted.dedup();
        let distinct_keys = sorted.len();

        let (probes, replies): (Vec<_>, Vec<_>) = fixture
            .index
            .probes
            .into_iter()
            .map(|(word, rows)| {
                (
                    CellWord::from(word),
                    rows.into_iter().map(RowNumber::from).collect::<Vec<_>>(),
                )
            })
            .unzip();
        let rows = RowCount::from(keys.len());
        let shape = file_word_shape();
        let stores = Stores::new(ColumnPoolService::new(kit.clone()), kit);
        Ok(Preparation {
            prepared: TablesPrepared {
                stores,
                shape,
                keys,
                probes,
            },
            expected: TablesExpected {
                rows,
                replies,
                distinct_keys,
            },
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let stores = state.stores.clone();
        let shape = state.shape.clone();
        let keys = &state.keys;
        let probes = &state.probes;
        std::thread::scope(|scope| {
            scope
                .spawn(move || {
                    let mut store = stores.worker(WorkerShare(Count::from(1)));
                    let step = store.prepare(&shape);
                    let mut writer = store.write(&step, RowCount::from(keys.len()));
                    for &word in keys {
                        writer.row(&[CellWord::from(1_u64), word]);
                    }
                    let table = writer.finish();
                    let Ok(packed) = store.pack(
                        &table,
                        CellWord::from(1_u64),
                        [
                            PackedColumn::Constant(CellWord::from(1_u64)),
                            PackedColumn::Original,
                        ],
                    ) else {
                        return TablesObserved {
                            rows: RowCount::from(0),
                            replies: Vec::new(),
                            distinct_keys: 0,
                        };
                    };
                    store.release(table);
                    let Ok(pop) = store.population(&step, &[&packed]) else {
                        return TablesObserved {
                            rows: RowCount::from(0),
                            replies: Vec::new(),
                            distinct_keys: 0,
                        };
                    };
                    let reader = store.read(&pop);
                    let rows = reader.rows();
                    let mut replies = Vec::with_capacity(probes.len());
                    for &probe in probes {
                        let mut matched = Vec::new();
                        reader.matching(ColumnNumber::from(1), probe, &mut matched);
                        replies.push(matched);
                    }
                    let distinct_keys = store.each_key(&pop, ColumnNumber::from(1)).len();
                    store.release(pop);
                    TablesObserved {
                        rows,
                        replies,
                        distinct_keys,
                    }
                })
                .join()
                .unwrap_or(TablesObserved {
                    rows: RowCount::from(0),
                    replies: Vec::new(),
                    distinct_keys: 0,
                })
        })
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "row-count",
            (actual.rows == expected.rows)
                .then_some(())
                .ok_or_else(|| ReplayError::new("population row count differs from capture")),
        );
        checks.check(
            "distinct-keys",
            (actual.distinct_keys == expected.distinct_keys)
                .then_some(())
                .ok_or_else(|| ReplayError::new("distinct key count differs from capture")),
        );
        checks.check(
            "probe-postings",
            (actual.replies == expected.replies)
                .then_some(())
                .ok_or_else(|| ReplayError::new("keyed lookup postings differ from capture")),
        );
    }
}

/// A filled table with unbuilt per-column indexes. Construction is outside the timed interval.
pub(crate) struct IndexPrepared<I: Instruments> {
    /// Owns the pooled buffers and the injected measuring adapter.
    store: ryo_store::Store<ColumnPoolService<I>, I>,
    /// Owned table populated with the captured keys during preparation.
    table: ryo_store::WorkerTable<ColumnPoolService<I>, I>,
    /// Probe keys in reference order.
    probes: Vec<CellWord>,
}

/// Build one lazy postings index and answer the original probes over that same index.
pub(crate) struct KeptIndexReplay;

impl<I: Instruments> ReplayCase<I> for KeptIndexReplay {
    const OPERATION: OperationId = OperationId::new("store.kept_indexes.build");
    type Prepared = IndexPrepared<I>;
    type Expected = Vec<Vec<RowNumber>>;
    type Output<'a> = Vec<Vec<RowNumber>>;

    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let fixture: TablesFixture = decode_capture(capture)?;
        check_operation_count(
            capture,
            <Self as ReplayCase<I>>::OPERATION,
            fixture.index.probes.len(),
        )?;
        let factory = Stores::new(ColumnPoolService::new(kit.clone()), kit);
        let mut store = factory.worker(WorkerShare(Count::from(1)));
        let step = store.prepare(&file_word_shape());
        let mut writer = store.write(&step, RowCount::from(fixture.index.keys.len()));
        for key in fixture.index.keys {
            writer.row(&[CellWord::from(1_u64), CellWord::from(key)]);
        }
        let table = writer.finish();
        let (probes, expected) = fixture
            .index
            .probes
            .into_iter()
            .map(|(key, rows)| {
                (
                    CellWord::from(key),
                    rows.into_iter().map(RowNumber::from).collect(),
                )
            })
            .unzip();
        Ok(Preparation {
            prepared: IndexPrepared {
                store,
                table,
                probes,
            },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let reader = state.store.read(&state.table);
        state
            .probes
            .iter()
            .map(|&key| reader.rows_of(ColumnNumber::from(1), key).0.to_vec())
            .collect()
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "recorded-postings",
            (actual == *expected).then_some(()).ok_or_else(|| {
                ReplayError::new("index probes differ from the captured ordered row ordinals")
            }),
        );
    }
}

/// Prescribed Divan benchmark (`tests.tsv:31`): two workers x 50 files x `words` words each.
/// Retains, packs, assembles, and consumes the joined bucket length inside the timed closure.
pub(crate) fn read_keep_and_finish(bencher: Bencher<'_, '_>, words: u32) {
    let stores = Stores::new(
        ColumnPoolService::new(instrumentation::Off),
        instrumentation::Off,
    );
    let shape = file_word_shape();
    let word_count = usize::try_from(words).unwrap_or(usize::MAX);
    bencher.bench_local(|| {
        let mut packed_all = Vec::with_capacity(BENCH_WORKERS * BENCH_FILES);
        std::thread::scope(|scope| {
            let mut handles = Vec::with_capacity(BENCH_WORKERS);
            for worker_id in 0..BENCH_WORKERS {
                let factory = stores.clone();
                let worker_shape = shape.clone();
                handles.push(scope.spawn(move || {
                    let mut store = factory.worker(WorkerShare(Count::from(BENCH_WORKERS)));
                    let step = store.prepare(&worker_shape);
                    let mut local = Vec::with_capacity(BENCH_FILES);
                    for file_idx in 0..BENCH_FILES {
                        let home = u64::try_from(worker_id * BENCH_FILES + file_idx + 1)
                            .unwrap_or(u64::MAX);
                        let mut writer = store.write_retained(&step, RowCount::from(word_count));
                        for word_idx in 0..word_count {
                            let value = home
                                .wrapping_mul(1024)
                                .wrapping_add(u64::try_from(word_idx).unwrap_or(u64::MAX));
                            writer.row(&[CellWord::from(home), CellWord::from(value)]);
                        }
                        let table = writer.finish();
                        if let Ok(packed) = store.pack(
                            &table,
                            CellWord::from(home),
                            [
                                PackedColumn::Constant(CellWord::from(home)),
                                PackedColumn::Original,
                            ],
                        ) {
                            local.push(packed);
                        }
                        store.release(table);
                    }
                    local
                }));
            }
            for handle in handles {
                if let Ok(mut batch) = handle.join() {
                    packed_all.append(&mut batch);
                }
            }
        });
        let mut coordinator = stores.worker(WorkerShare(Count::from(1)));
        let step = coordinator.prepare(&shape);
        let refs: Vec<_> = packed_all.iter().collect();
        if let Ok(population) = coordinator.population(&step, &refs) {
            let joined_rows = coordinator.read(&population).rows();
            let _observed = black_box(joined_rows);
            coordinator.release(population);
        }
    });
}

/// Growth benchmark timing steady pooled `write` + `finish` + `release` at `count` rows.
pub(crate) fn write_and_release(bencher: Bencher<'_, '_>, count: u32) {
    let stores = Stores::new(
        ColumnPoolService::new(instrumentation::Off),
        instrumentation::Off,
    );
    let mut store = stores.worker(WorkerShare(Count::from(1)));
    let shape = file_word_shape();
    let step = store.prepare(&shape);
    let rows = usize::try_from(count).unwrap_or(usize::MAX);
    bencher.bench_local(|| {
        let mut writer = store.write(&step, RowCount::from(rows));
        for idx in 0..rows {
            let word = CellWord::from(u64::try_from(idx).unwrap_or(u64::MAX));
            writer.row(&[CellWord::from(1_u64), word]);
        }
        let table = writer.finish();
        let _observed = black_box(store.read(&table).rows());
        store.release(table);
    });
}
