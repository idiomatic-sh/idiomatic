//! Replay workloads for the table service.

use crate::builder::{
    Packed, PopulationInput, PopulationOracle, PreparedShape, SourceRows, Table, TablesFixture,
    Worker, WrittenRows, captured_table, check_operation_count, decode_capture, file_word_shape,
    pack_file, postings, prepare_population, source_rows, verify_file_rows, verify_rows,
    write_rows,
};

use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_table::answer_write::interface::AnswerWriteServicePort as _;
use ryo_table::fill_writer::interface::FillWriterServicePort as _;
use ryo_table::table::types::AnswerLocation;
use ryo_table::table::types::FileRenumbering;
use ryo_table::table::types::Half;
use ryo_table::table::types::WordRenumbering;
use ryo_table::tables::interface::TablesServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

use ryo_table::pack_tables::interface::PackTablesServicePort as _;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::ColumnNumber;
use ryo_table::table::types::Count;
use ryo_table::table::types::PackedColumn;
use ryo_table::table::types::RowCount;
use ryo_table::table::types::RowNumber;
use ryo_table::table::types::ShapeColumn;
use ryo_table::table_read::interface::TableReadServicePort as _;
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::tables::types::WorkerShare;

/// Prepared state for `TablesReplay`.
pub(crate) struct TablesPrepared<F> {
    /// Store factory parameterized by the replay's measuring adapter.
    stores: F,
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
    /// Count of distinct sorted keys produced by `WorkerTablesServicePort::each_key`.
    distinct_keys: usize,
}

/// Expected oracle outputs for `TablesReplay`.
#[derive(Eq, PartialEq)]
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

impl<F> ReplayCase<RecordingKit, F> for TablesReplay
where
    F: TablesServicePort + Clone + Send + 'static,
    F::Store: 'static,
{
    const OPERATION: OperationId = OperationId::new("store.tables.pack_and_probe");
    type Prepared = TablesPrepared<F>;
    type Expected = TablesExpected;
    type Output<'a> = TablesObserved;

    fn prepare(
        capture: &Capture,
        kit: F,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let fixture: TablesFixture = decode_capture(capture)?;
        check_operation_count(
            capture,
            <Self as ReplayCase<RecordingKit, F>>::OPERATION,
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
        let stores = kit;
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
pub(crate) struct IndexPrepared<F: TablesServicePort> {
    /// Owns the pooled buffers and the injected measuring adapter.
    store: Worker<F>,
    /// Owned table populated with the captured keys during preparation.
    table: Table<F>,
    /// Probe keys in reference order.
    probes: Vec<CellWord>,
}

/// Build one lazy postings index and answer the original probes over that same index.
pub(crate) struct KeptIndexReplay;

impl<F> ReplayCase<RecordingKit, F> for KeptIndexReplay
where
    F: TablesServicePort + Clone + Send + 'static,
    F::Store: 'static,
{
    const OPERATION: OperationId = OperationId::new("store.kept_indexes.build");
    type Prepared = IndexPrepared<F>;
    type Expected = Vec<Vec<RowNumber>>;
    type Output<'a> = Vec<Vec<RowNumber>>;

    fn prepare(
        capture: &Capture,
        kit: F,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let fixture: TablesFixture = decode_capture(capture)?;
        check_operation_count(
            capture,
            <Self as ReplayCase<RecordingKit, F>>::OPERATION,
            fixture.index.probes.len(),
        )?;
        let factory = kit;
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

use ryo_replay::RecordingKit;

use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::errors::TableError;
use ryo_table::table_fill::interface::TableFillServicePort as _;

/// Select exactly one lifecycle call, with every finished row checked after recording.
macro_rules! write_case {
    ($name:ident,$point:literal) => {
        #[doc=concat!("Replay one production ",$point," call with captured worker rows.")]
        pub(crate) struct $name;
        impl<F> ReplayCase<RecordingKit, F> for $name
        where
            F: TablesServicePort + Clone + Send + 'static,
            F::Store: 'static,
        {
            const OPERATION: OperationId = OperationId::new($point);
            type Prepared = SourceRows<F>;
            type Expected = Vec<u64>;
            type Output<'a> = WrittenRows<F>;
            fn prepare(
                capture: &Capture,
                kit: F,
            ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
                let prepared = source_rows(
                    capture,
                    <Self as ReplayCase<RecordingKit, F>>::OPERATION,
                    kit,
                )?;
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
        impl<F> ReplayCase<RecordingKit, F> for $case
        where
            F: TablesServicePort + Clone + Send + 'static,
            F::Store: 'static,
        {
            const OPERATION: OperationId = OperationId::new($point);
            type Prepared = WrittenRows<F>;
            type Expected = Vec<u64>;
            type Output<'a> = (&'a Worker<F>, Result<Packed<F>, TableError>);
            fn prepare(
                capture: &Capture,
                kit: F,
            ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
                captured_table(
                    capture,
                    <Self as ReplayCase<RecordingKit, F>>::OPERATION,
                    kit,
                )
            }
            fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
                let packed = pack_file(state, 3_u64);
                (&state.0, packed)
            }
            fn verify<'a>(
                expected: &Self::Expected,
                actual: Self::Output<'a>,
                checks: &mut OracleChecks,
            ) where
                Self::Prepared: 'a,
            {
                let reader = actual.1.as_ref().map(|block| actual.0.packed(block));
                verify_file_rows(3_u64, expected, reader.as_ref().ok(), checks);
            }
        }
    };
}
pack_case!(PackReplay, "store.tables.pack");
pack_case!(EncoderReplay, "store.pack.slice");

/// Omit the second descriptor on a populated two-column table.
pub(crate) struct ShortPackReplay;
impl<F> ReplayCase<RecordingKit, F> for ShortPackReplay
where
    F: TablesServicePort + Clone + Send + 'static,
    F::Store: 'static,
{
    const OPERATION: OperationId = OperationId::new("store.tables.pack_short");
    type Prepared = WrittenRows<F>;
    type Expected = TableError;
    type Output<'a> = (&'a Worker<F>, Result<Packed<F>, TableError>);
    fn prepare(
        capture: &Capture,
        kit: F,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let table = captured_table(
            capture,
            <Self as ReplayCase<RecordingKit, F>>::OPERATION,
            kit,
        )?;
        Ok(Preparation {
            prepared: table.prepared,
            expected: TableError::WrongColumnCount {
                filled: Count::from(1),
                shape: Count::from(2),
            },
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let packed = state
            .0
            .pack(&state.1, CellWord::from(1_u64), [PackedColumn::Original]);
        (&state.0, packed)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "descriptor-width-refusal",
            (actual.1.as_ref().err() == Some(expected))
                .then_some(())
                .ok_or_else(|| {
                    ReplayError::new("missing descriptor must report actual and declared widths")
                }),
        );
    }
}

/// Use either the whole-population index or the file-local posting list.
macro_rules! population_case {
    ($name:ident,$point:literal,$piece:literal) => {
        #[doc=concat!("Measure one ",$point," call using an initially unindexed packed file.")]
        pub(crate) struct $name;
        impl<F> ReplayCase<RecordingKit, F> for $name
        where
            F: TablesServicePort + Clone + Send + 'static,
            F::Store: 'static,
        {
            const OPERATION: OperationId = OperationId::new($point);
            type Prepared = PopulationInput<F>;
            type Expected = PopulationOracle;
            type Output<'a> = Option<(&'a Worker<F>, Table<F>, Vec<Vec<RowNumber>>)>;
            fn prepare(
                capture: &Capture,
                kit: F,
            ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
                prepare_population(
                    capture,
                    <Self as ReplayCase<RecordingKit, F>>::OPERATION,
                    kit,
                )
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
impl<F> ReplayCase<RecordingKit, F> for DistinctReplay
where
    F: TablesServicePort + Clone + Send + 'static,
    F::Store: 'static,
{
    const OPERATION: OperationId = OperationId::new("store.tables.distinct");
    type Prepared = (Worker<F>, Option<Table<F>>);
    type Expected = Vec<u64>;
    type Output<'a> = Option<(&'a Worker<F>, Table<F>)>;
    fn prepare(
        capture: &Capture,
        kit: F,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let source = captured_table(
            capture,
            <Self as ReplayCase<RecordingKit, F>>::OPERATION,
            kit,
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
impl<F> ReplayCase<RecordingKit, F> for TranslateReplay
where
    F: TablesServicePort + Clone + Send + 'static,
    F::Store: 'static,
{
    const OPERATION: OperationId = OperationId::new("store.reader.translate");
    type Prepared = WrittenRows<F>;
    type Expected = Vec<u64>;
    type Output<'a> = [Vec<u64>; 2];
    fn prepare(
        capture: &Capture,
        kit: F,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (factory, keys) = source_rows(
            capture,
            <Self as ReplayCase<RecordingKit, F>>::OPERATION,
            kit,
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
        let slot = filler
            .filled()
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
impl<F> ReplayCase<RecordingKit, F> for AnswersReplay
where
    F: TablesServicePort + Clone + Send + 'static,
    F::Store: 'static,
{
    const OPERATION: OperationId = OperationId::new("store.tables.answers");
    type Prepared = (Worker<F>, PreparedShape<F>, Vec<u64>);
    type Expected = Vec<u64>;
    type Output<'a> = <F::Store as WorkerTablesServicePort>::Answers;
    fn prepare(
        capture: &Capture,
        kit: F,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (factory, keys) = source_rows(
            capture,
            <Self as ReplayCase<RecordingKit, F>>::OPERATION,
            kit,
        )?;
        let mut store = factory.worker(WorkerShare(Count::from(1)));
        let step = store.prepare(&file_word_shape());
        Ok(Preparation {
            expected: keys.clone(),
            prepared: (store, step, keys),
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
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
impl<F> ReplayCase<RecordingKit, F> for ReceiveReplay
where
    F: TablesServicePort + Clone + Send + 'static,
    F::Store: 'static,
{
    const OPERATION: OperationId = OperationId::new("store.tables.renumber");
    type Prepared = (Worker<F>, Option<Packed<F>>);
    type Expected = Vec<u64>;
    type Output<'a> = Option<(&'a Worker<F>, Packed<F>, ryo_table::table::types::KeyReach)>;
    fn prepare(
        capture: &Capture,
        kit: F,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let source = source_rows(
            capture,
            <Self as ReplayCase<RecordingKit, F>>::OPERATION,
            kit,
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
        let received = state.0.renumber(
            state.1.take()?,
            FileRenumbering(&[Half::from(0), Half::from(2)]),
            WordRenumbering(&[]),
        );
        let step = state.0.prepare(&file_word_shape());
        let table = state.0.population(&step, &[&received]).ok()?;
        Some((
            &state.0,
            received,
            state.0.reach(&table, ColumnNumber::from(0)),
        ))
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verify_file_rows(
            2_u64,
            expected,
            actual
                .as_ref()
                .map(|(store, table, _)| store.packed(table))
                .as_ref(),
            checks,
        );
        checks.check(
            "remapped-home",
            matches!(
                actual,
                Some((_, _, ryo_table::table::types::KeyReach::FilePieces))
            )
            .then_some(())
            .ok_or_else(|| ReplayError::new("remapped file no longer routes to its own piece")),
        );
    }
}

/// Probe a known captured key on a fresh worker, replacing a stale caller buffer.
pub(crate) struct MatchReplay;
impl<F> ReplayCase<RecordingKit, F> for MatchReplay
where
    F: TablesServicePort + Clone + Send + 'static,
    F::Store: 'static,
{
    const OPERATION: OperationId = OperationId::new("store.reader.matching");
    type Prepared = (Worker<F>, Table<F>, CellWord, Vec<RowNumber>);
    type Expected = Vec<RowNumber>;
    type Output<'a> = &'a [RowNumber];
    fn prepare(
        capture: &Capture,
        kit: F,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let source = captured_table(
            capture,
            <Self as ReplayCase<RecordingKit, F>>::OPERATION,
            kit,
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

impl ryo_replay::Counterexample<KeptIndexReplay> for RowNumber {
    fn change(&mut self) -> Result<(), ReplayError> {
        *self = (u32::from(*self) ^ 1).into();
        Ok(())
    }
}

impl ryo_replay::Counterexample<MatchReplay> for RowNumber {
    fn change(&mut self) -> Result<(), ReplayError> {
        *self = (u32::from(*self) ^ 1).into();
        Ok(())
    }
}

impl<Owner: ?Sized> ryo_replay::Counterexample<Owner> for TablesExpected {
    fn change(&mut self) -> Result<(), ReplayError> {
        self.distinct_keys ^= 1;
        Ok(())
    }
}

impl ryo_replay::Counterexample<ShortPackReplay> for TableError {
    fn change(&mut self) -> Result<(), ReplayError> {
        *self = if matches!(self, Self::MissingPublicNull) {
            Self::UnequalColumnLengths
        } else {
            Self::MissingPublicNull
        };
        Ok(())
    }
}
