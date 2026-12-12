//! Replay workloads for the table service.

use crate::builder::{
    SourceRows, TablesFixture, captured_table, check_operation_count, decode_capture,
    file_word_shape, pack_file, postings, source_rows, source_with_probes, verify_file_rows,
    verify_rows, write_rows,
};

use instrumentation::Instruments;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_store::{ColumnPoolService, Stores};
use ryo_table::{
    CellKind, CellWord, ColumnNumber, Count, PackTables as _, PackedColumn, RowCount, RowNumber,
    Shape, ShapeColumn, StoreFactory as _, TableRead as _, TableWrite as _, Tables as _,
    WorkerShare,
};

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
    store: Store<ColumnPoolService<I>, I>,
    /// Owned table populated with the captured keys during preparation.
    table: WorkerTable<ColumnPoolService<I>, I>,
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
        postings(&reader, &state.probes)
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

use ryo_replay::{ComponentKit, RecordingKit};
use ryo_store::{PackedTable, Store, WorkerTable};
use ryo_table::{StoredRead as _, TableError, TableFill as _};

/// One worker and its measured production collaborators.
type MeasuredStore = Store<ColumnPoolService<ComponentKit>, ComponentKit>;
/// Worker-owned handle to captured rows.
type MeasuredTable = WorkerTable<ColumnPoolService<ComponentKit>, ComponentKit>;

/// Select exactly one lifecycle call, with every finished row checked after recording.
macro_rules! write_case {
    ($name:ident,$point:literal) => {
        #[doc=concat!("Replay one production ",$point," call with captured worker rows.")]
        pub(crate) struct $name;
        impl ReplayCase<RecordingKit> for $name {
            const OPERATION: OperationId = OperationId::new($point);
            type Prepared = SourceRows;
            type Expected = Vec<u64>;
            type Output<'a> = (MeasuredStore, MeasuredTable);
            fn prepare(
                capture: &Capture,
                kit: RecordingKit,
            ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
                let prepared = source_rows(capture, Self::OPERATION, kit.at_point($point))?;
                Ok(Preparation {
                    expected: prepared.1.clone(),
                    prepared,
                })
            }
            fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
                write_rows(state)
            }
            fn verify<'a>(
                expected: &Self::Expected,
                actual: Self::Output<'a>,
                checks: &mut OracleChecks,
            ) where
                Self::Prepared: 'a,
            {
                verify_rows(expected, Some(&actual.0.read(&actual.1)), checks);
            }
        }
    };
}
write_case!(PrepareReplay, "store.tables.prepare");
write_case!(OwnedReplay, "store.table.owned");
write_case!(WorkerReplay, "store.factory.worker");
write_case!(FinishReplay, "store.writer.finish");

/// Read every packed key after running the selected pack stage.
macro_rules! pack_case {
    ($case:ident,$point:literal) => {
        #[doc=concat!("Verify packed file and key cells after ",$point,".")]
        pub(crate) struct $case;
        impl ReplayCase<RecordingKit> for $case {
            const OPERATION: OperationId = OperationId::new($point);
            type Prepared = (MeasuredStore, MeasuredTable);
            type Expected = Vec<u64>;
            type Output<'a> = Result<PackedTable, TableError>;
            fn prepare(
                capture: &Capture,
                kit: RecordingKit,
            ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
                captured_table(capture, Self::OPERATION, kit.at_point($point))
            }
            fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
                pack_file(state, 3_u64)
            }
            fn verify<'a>(
                expected: &Self::Expected,
                actual: Self::Output<'a>,
                checks: &mut OracleChecks,
            ) where
                Self::Prepared: 'a,
            {
                verify_file_rows(3_u64, expected, actual.as_ref().ok(), checks);
            }
        }
    };
}
pack_case!(PackReplay, "store.tables.pack");
pack_case!(EncoderReplay, "store.pack.slice");

/// Omit the second descriptor on a populated two-column table.
pub(crate) struct ShortPackReplay;
impl ReplayCase<RecordingKit> for ShortPackReplay {
    const OPERATION: OperationId = OperationId::new("store.tables.pack_short");
    type Prepared = (MeasuredStore, MeasuredTable);
    type Expected = TableError;
    type Output<'a> = Result<PackedTable, TableError>;
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let table = captured_table(capture, Self::OPERATION, kit.at_point("store.tables.pack"))?;
        Ok(Preparation {
            prepared: table.prepared,
            expected: TableError::WrongColumnCount {
                filled: Count::from(1),
                shape: Count::from(2),
            },
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state
            .0
            .pack(&state.1, CellWord::from(1_u64), [PackedColumn::Original])
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "descriptor-width-refusal",
            (actual.as_ref().err() == Some(expected))
                .then_some(())
                .ok_or_else(|| {
                    ReplayError::new("missing descriptor must report actual and declared widths")
                }),
        );
    }
}

/// One populated file with independent keys for hits, misses and repeated lookups.
type PopulationInput = (
    MeasuredStore,
    ryo_store::PreparedShape,
    PackedTable,
    Vec<CellWord>,
);
/// Original file order and independently recorded or enumerated postings.
type PopulationOracle = (Vec<u64>, Vec<Vec<RowNumber>>);

/// Restore a packed file and extend the recorded probes with every populated key.
/// The Ruff and VS Code traces only recorded misses.
fn prepare_population(
    capture: &Capture,
    operation: OperationId,
    kit: ComponentKit,
) -> Result<Preparation<PopulationInput, PopulationOracle>, ReplayError> {
    let (source, probes) = source_with_probes(capture, operation, kit)?;
    let mut table = write_rows(&source);
    let packed = pack_file(&mut table, 1_u64).map_err(|err| ReplayError::new(err.to_string()))?;
    let (mut store, original) = table;
    store.release(original);
    let step = store.prepare(&file_word_shape());
    let mut all_keys = std::collections::BTreeMap::<u64, Vec<u32>>::new();
    for (row, &key) in (0_u32..).zip(&source.1) {
        all_keys.entry(key).or_default().push(row);
    }
    let (keys, replies) = probes
        .into_iter()
        .chain(all_keys)
        .map(|(key, rows)| {
            (
                CellWord::from(key),
                rows.into_iter().map(RowNumber::from).collect(),
            )
        })
        .unzip();
    Ok(Preparation {
        prepared: (store, step, packed, keys),
        expected: (source.1, replies),
    })
}

/// Use either the whole-population index or the file-local posting list.
macro_rules! population_case {
    ($name:ident,$point:literal,$piece:literal) => {
        #[doc=concat!("Measure one ",$point," call using an initially unindexed packed file.")]
        pub(crate) struct $name;
        impl ReplayCase<RecordingKit> for $name {
            const OPERATION: OperationId = OperationId::new($point);
            type Prepared = PopulationInput;
            type Expected = PopulationOracle;
            type Output<'a> = Option<(&'a MeasuredStore, MeasuredTable, Vec<Vec<RowNumber>>)>;
            fn prepare(
                capture: &Capture,
                kit: RecordingKit,
            ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
                prepare_population(capture, Self::OPERATION, kit.at_point($point))
            }
            fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
                let (store, step, packed, probes) = state;
                let table = store.population(step, &[packed]).ok()?;
                let answers = if $piece {
                    let mut pieces =
                        store.pieces(&table, ColumnNumber::from(0), CellWord::from(1_u64));
                    let piece = pieces.next()?;
                    if pieces.next().is_some() {
                        return None;
                    }
                    postings(&piece, probes)
                } else {
                    postings(&store.read(&table), probes)
                };
                Some((store, table, answers))
            }
            fn verify<'a>(
                expected: &Self::Expected,
                actual: Self::Output<'a>,
                checks: &mut OracleChecks,
            ) where
                Self::Prepared: 'a,
            {
                let reader = actual.as_ref().map(|(store, table, _)| store.read(table));
                verify_rows(&expected.0, reader.as_ref(), checks);
                checks.check(
                    "ordered-postings",
                    actual
                        .as_ref()
                        .is_some_and(|(_, _, rows)| *rows == expected.1)
                        .then_some(())
                        .ok_or_else(|| ReplayError::new("captured and enumerated postings differ")),
                );
            }
        }
    };
}
population_case!(AssembleReplay, "store.tables.population", false);
population_case!(MaterializeReplay, "store.population.full", false);
population_case!(PostingsReplay, "store.population.postings", true);

/// Drop duplicate rows, checking the first occurrence order, including all-distinct inputs.
pub(crate) struct DistinctReplay;
impl ReplayCase<RecordingKit> for DistinctReplay {
    const OPERATION: OperationId = OperationId::new("store.tables.distinct");
    type Prepared = (MeasuredStore, Option<MeasuredTable>);
    type Expected = Vec<u64>;
    type Output<'a> = Option<(&'a MeasuredStore, MeasuredTable)>;
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let source = captured_table(
            capture,
            Self::OPERATION,
            kit.at_point("store.tables.distinct"),
        )?;
        let mut seen = std::collections::BTreeSet::new();
        let mut expected = source.expected;
        expected.retain(|key| seen.insert(*key));
        let (store, table) = source.prepared;
        Ok(Preparation {
            prepared: (store, Some(table)),
            expected,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let table = state.0.distinct(state.1.take()?);
        Some((&state.0, table))
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let reader = actual.as_ref().map(|(store, table)| store.read(table));
        verify_rows(expected, reader.as_ref(), checks);
    }
}

/// Encode captured numeric keys as file-local node ordinals and exercise lazy provider translation.
pub(crate) struct TranslateReplay;
impl ReplayCase<RecordingKit> for TranslateReplay {
    const OPERATION: OperationId = OperationId::new("store.reader.translate");
    type Prepared = (MeasuredStore, MeasuredTable);
    type Expected = Vec<u64>;
    type Output<'a> = [Vec<u64>; 2];
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (factory, keys) = source_rows(
            capture,
            Self::OPERATION,
            kit.at_point("store.reader.translate"),
        )?;
        let mut store = factory.worker(WorkerShare(Count::from(1)));
        let shape = Shape::from(vec![ShapeColumn {
            name: "node".to_owned().into(),
            kind: CellKind::Node,
        }]);
        let step = store.prepare(&shape);
        let mut filler = store.write_filled(&step);
        let column = keys
            .iter()
            .map(|&key| {
                u32::try_from(key)
                    .map(|id| CellWord::from((1_u64 << 32_u32) | u64::from(id)))
                    .map_err(|err| ReplayError::new(err.to_string()))
            })
            .collect::<Result<_, _>>()?;
        filler.column(column);
        let slot = store
            .filled(filler)
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let table = store.bound(&slot);
        Ok(Preparation {
            prepared: (store, table),
            expected: keys,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let reader = state.0.read(&state.1);
        std::array::from_fn(|_| {
            (0_u32..)
                .take(usize::from(reader.rows()))
                .map(|row| u64::from(reader.cell(RowNumber::from(row), ColumnNumber::from(0))))
                .collect()
        })
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        for (label, values) in ["initial-ordinals", "cached-ordinals"]
            .into_iter()
            .zip(actual)
        {
            checks.check(
                label,
                (values == *expected)
                    .then_some(())
                    .ok_or_else(|| ReplayError::new("file half leaked or node ordinals changed")),
            );
        }
    }
}

/// Exercise the allocated answer writer by publishing the captured key and its one-based row.
pub(crate) struct AnswersReplay;
impl ReplayCase<RecordingKit> for AnswersReplay {
    const OPERATION: OperationId = OperationId::new("store.tables.answers");
    type Prepared = (MeasuredStore, ryo_store::PreparedShape, Vec<u64>);
    type Expected = Vec<u64>;
    type Output<'a> = ryo_store::AnswerRows;
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (factory, keys) = source_rows(
            capture,
            Self::OPERATION,
            kit.at_point("store.tables.answers"),
        )?;
        let mut store = factory.worker(WorkerShare(Count::from(1)));
        let step = store.prepare(&file_word_shape());
        Ok(Preparation {
            expected: keys.clone(),
            prepared: (store, step, keys),
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        use ryo_table::{AnswerLocation, AnswerWrite as _, Half};
        let mut writer = state
            .0
            .write_answers(&state.1, RowCount::from(state.2.len()));
        for (line, &key) in (1_u32..).zip(&state.2) {
            writer.answer(
                Box::new([CellWord::from(1_u64), CellWord::from(key)]),
                AnswerLocation {
                    line: Half::from(line),
                    column: Half::from(2_u32),
                },
            );
        }
        writer.finish()
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "answer-shape",
            (actual.width() == Count::from(4)
                && [0_u32, 1, 2, 3].map(|column| actual.kind(ColumnNumber::from(column)))
                    == [
                        CellKind::File,
                        CellKind::Number,
                        CellKind::Number,
                        CellKind::Number,
                    ])
            .then_some(())
            .ok_or_else(|| ReplayError::new("answer columns differ")),
        );
        let matches = usize::from(actual.rows()) == expected.len()
            && expected.iter().zip(0_u32..).all(|(&key, row)| {
                [0_u32, 1, 2, 3].map(|column| {
                    u64::from(actual.cell(RowNumber::from(row), ColumnNumber::from(column)))
                }) == [1, key, u64::from(row) + 1, 2]
            });
        checks.check(
            "located-rows",
            matches
                .then_some(())
                .ok_or_else(|| ReplayError::new("located answer contents differ")),
        );
    }
}

/// Receive a packed file from a worker whose file one is coordinator file two.
pub(crate) struct ReceiveReplay;
impl ReplayCase<RecordingKit> for ReceiveReplay {
    const OPERATION: OperationId = OperationId::new("store.tables.renumber");
    type Prepared = (MeasuredStore, Option<PackedTable>);
    type Expected = Vec<u64>;
    type Output<'a> = Option<(PackedTable, ryo_table::KeyReach)>;
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let source = source_rows(
            capture,
            Self::OPERATION,
            kit.at_point("store.tables.renumber"),
        )?;
        let mut sender = write_rows(&source);
        let packed =
            pack_file(&mut sender, 1_u64).map_err(|err| ReplayError::new(err.to_string()))?;
        sender.0.release(sender.1);
        drop(sender.0);
        let store = source.0.worker(WorkerShare(Count::from(1)));
        Ok(Preparation {
            prepared: (store, Some(packed)),
            expected: source.1,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        use ryo_table::{FileRenumbering, Half, WordRenumbering};
        let received = state.0.renumber(
            state.1.take()?,
            FileRenumbering(&[Half::from(0), Half::from(2)]),
            WordRenumbering(&[]),
        );
        let step = state.0.prepare(&file_word_shape());
        let table = state.0.population(&step, &[&received]).ok()?;
        Some((received, state.0.reach(&table, ColumnNumber::from(0))))
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verify_file_rows(
            2_u64,
            expected,
            actual.as_ref().map(|(table, _)| table),
            checks,
        );
        checks.check(
            "remapped-home",
            matches!(actual, Some((_, ryo_table::KeyReach::FilePieces)))
                .then_some(())
                .ok_or_else(|| ReplayError::new("remapped file no longer routes to its own piece")),
        );
    }
}

/// Probe a known captured key on a fresh worker, replacing a stale caller buffer.
pub(crate) struct MatchReplay;
impl ReplayCase<RecordingKit> for MatchReplay {
    const OPERATION: OperationId = OperationId::new("store.reader.matching");
    type Prepared = (MeasuredStore, MeasuredTable, CellWord, Vec<RowNumber>);
    type Expected = Vec<RowNumber>;
    type Output<'a> = &'a [RowNumber];
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let source = captured_table(
            capture,
            Self::OPERATION,
            kit.at_point("store.reader.matching"),
        )?;
        let key = *source
            .expected
            .first()
            .ok_or_else(|| ReplayError::new("expected populated source table"))?;
        let expected = source
            .expected
            .iter()
            .zip(0_u32..)
            .filter_map(|(&value, row)| (value == key).then_some(RowNumber::from(row)))
            .collect();
        let (store, table) = source.prepared;
        Ok(Preparation {
            prepared: (
                store,
                table,
                CellWord::from(key),
                vec![RowNumber::from(u32::MAX)],
            ),
            expected,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        use ryo_table::TableRead as _;
        state
            .0
            .read(&state.1)
            .matching(ColumnNumber::from(1), state.2, &mut state.3);
        &state.3
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "matched-row-ordinals",
            (actual == expected)
                .then_some(())
                .ok_or_else(|| ReplayError::new("incorrect file-relative row ordinals")),
        );
    }
}
