//! Replay workloads for the table service.

use crate::builder::{
    IndexPrepared, PopulationInput, PopulationOracle, SourceRows, TablesExpected, TablesObserved,
    TablesPrepared, WrittenRows, captured_table, file_word_shape, pack_file, postings,
    prepare_population, source_rows, verify_file_rows, verify_rows, write_rows,
};

/// Worker created by the caller's selected factory.
type Worker<F> = <F as TablesServicePort>::Store;
/// Worker-owned table retained for the operation.
type Table<F> = <Worker<F> as PackTablesServicePort>::Table;
/// Packed table that can leave its worker.
type Packed<F> = <Worker<F> as PackTablesServicePort>::Packed;
/// Prepared shape bound to a worker.
type PreparedShape<F> = <Worker<F> as WorkerTablesServicePort>::Prepared;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_table::answer_write::interface::AnswerWriteServicePort as _;
use ryo_table::fill_writer::interface::FillWriterServicePort as _;
use ryo_table::table::types::AnswerLocation;
use ryo_table::table::types::FileRenumbering;
use ryo_table::table::types::Half;
use ryo_table::table::types::WordRenumbering;
use ryo_table::tables::interface::TablesServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

use ryo_table::pack_tables::interface::PackTablesServicePort;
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
        crate::builder::prepare_tables(
            capture,
            <Self as ReplayCase<RecordingKit, F>>::OPERATION,
            kit,
        )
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
        crate::builder::verify_tables(expected, &actual, checks);
    }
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
        crate::builder::prepare_index(
            capture,
            <Self as ReplayCase<RecordingKit, F>>::OPERATION,
            kit,
        )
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
        let raw = store.raw(&slot);
        let cursor = raw.column(ColumnNumber::from(0));
        let direct = cursor.direct_slice();
        if !matches!(direct,DirectSlice::Contiguous(values) if values.len()==keys.len())
            || !keys.iter().zip(0_u32..).all(|(&key, row)| {
                u64::from(cursor.at(RowNumber::from(row))) == ((1_u64 << 32_u32) | key)
            })
        {
            return Err(ReplayError::new(
                "provider node ordinals changed before binding",
            ));
        }
        if store.words_bound(&slot) != WordBinding::Unbound {
            return Err(ReplayError::new("unexpected provider dictionary"));
        }
        let dictionary = ryo_table::factory::new(
            instrumentation::Off,
            ryo_table::row_lookup::types::IndexSpare::default(),
        );
        store.bind_words(
            &slot,
            dictionary.word_map(
                WordRenumbering(&[]),
                dictionary.reserved_words(CellWord::from(0_u64)),
            ),
        );
        if store.words_bound(&slot) != WordBinding::Bound {
            return Err(ReplayError::new("provider dictionary was not installed"));
        }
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
        crate::builder::verify_answers(expected, &actual, checks);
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
        crate::builder::prepare_match(
            capture,
            <Self as ReplayCase<RecordingKit, F>>::OPERATION,
            kit,
        )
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

use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::table::interface::TableServicePort as _;
use ryo_table::table::types::{DirectSlice, PopulationEquality, WordBinding};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;

/// Open a transported block and read its file and keys without decoding whole columns.
pub(crate) struct PackedOpenReplay;
impl<F> ReplayCase<RecordingKit, F> for PackedOpenReplay
where
    F: TablesServicePort + 'static,
    F::Store: 'static,
{
    const OPERATION: OperationId = OperationId::new("store.packed.open");
    type Prepared = (Worker<F>, Packed<F>);
    type Expected = Vec<u64>;
    type Output<'a> = (Count, [CellKind; 2], Vec<[u64; 2]>);
    fn prepare(
        capture: &Capture,
        kit: F,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let source = captured_table(
            capture,
            <Self as ReplayCase<RecordingKit, F>>::OPERATION,
            kit,
        )?;
        let (mut store, original) = source.prepared;
        let prepared = store.prepare(&file_word_shape());
        let reader = store.columns(&original);
        let mut writer = store.write_prefix(&prepared, reader.width(), reader.rows());
        let projected = [0_u32, 1].into_iter().map(|ordinal| {
            let cursor = reader.column(ColumnNumber::from(ordinal));
            (0_u32..)
                .take(usize::from(reader.rows()))
                .map(move |row| cursor.at(RowNumber::from(row)))
        });
        writer.gather(projected, reader.rows());
        let copy = writer.finish();
        if store.same_rows(&original, &copy) != PopulationEquality::Same {
            return Err(ReplayError::new("gather changed projected file rows"));
        }
        let mut state = (store, copy);
        let packed =
            pack_file(&mut state, 1_u64).map_err(|err| ReplayError::new(err.to_string()))?;
        let population = state
            .0
            .population(&prepared, &[&packed])
            .map_err(|err| ReplayError::new(err.to_string()))?;
        if state
            .0
            .pieces(&population, ColumnNumber::from(0), CellWord::from(1_u64))
            .count()
            != 1
        {
            return Err(ReplayError::new(
                "packed file is missing from the population",
            ));
        }
        Ok(Preparation {
            prepared: (state.0, packed),
            expected: source.expected,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let reader = state.0.packed(&state.1);
        let kinds = [0_u32, 1].map(|column| reader.kind(ColumnNumber::from(column)));
        let values = (0_u32..)
            .take(usize::from(reader.rows()))
            .map(|row| {
                [0_u32, 1].map(|column| {
                    u64::from(reader.cell(RowNumber::from(row), ColumnNumber::from(column)))
                })
            })
            .collect();
        (reader.width(), kinds, values)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        crate::builder::verify_packed(expected, actual, checks);
    }
}
