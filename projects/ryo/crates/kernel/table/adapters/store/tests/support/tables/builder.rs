//! Pinned store capture, worker setup and independent row verification.
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayError};

use ryo_table::stored_read::interface::StoredReadServicePort;
use ryo_table::table::errors::TableError;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::Count;
use ryo_table::table::types::PackedColumn;
use ryo_table::table::types::RowCount;
use ryo_table::table::types::RowNumber;
use ryo_table::table::types::ShapeColumn;
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::tables::types::WorkerShare;

use ryo_table::pack_tables::interface::PackTablesServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// Worker created by the caller's selected factory.
type Worker<F> = <F as TablesServicePort>::Store;
/// Worker-owned table retained for the operation.
type Table<F> = <Worker<F> as PackTablesServicePort>::Table;
/// Packed table that can leave its worker.
type Packed<F> = <Worker<F> as PackTablesServicePort>::Packed;
/// Prepared shape bound to a worker.
type PreparedShape<F> = <Worker<F> as WorkerTablesServicePort>::Prepared;
/// A worker together with its independently readable table.
pub(crate) type WrittenRows<F> = (Worker<F>, Table<F>);

/// Magic prefix guarding `RYOREPL1` capture payloads.
const MAGIC: &[u8; 8] = b"RYOREPL1";

/// Decodes a `RYOREPL1` structured capture payload from `capture`.
fn decode_capture(capture: &Capture) -> Result<TablesFixture, ReplayError> {
    let bytes = capture.file("capture.bin")?;
    let body = bytes
        .strip_prefix(MAGIC)
        .ok_or_else(|| ReplayError::new("capture payload missing RYOREPL1 magic"))?;
    let fixture: TablesFixture = serde_json::from_slice(body)
        .map_err(|error| ReplayError::new(format!("invalid capture payload: {error}")))?;
    let widths = std::str::from_utf8(capture.file("pool-expected-widths.txt")?)
        .map_err(|error| ReplayError::new(error.to_string()))?;
    let actual = fixture
        .columns
        .iter()
        .map(|(names, kinds, _, _)| (names.len(), kinds.len()));
    if !actual.map(Ok).eq(widths
        .lines()
        .map(|line| line.parse::<usize>().map(|width| (width, width))))
    {
        return Err(ReplayError::new("captured table schema widths changed"));
    }
    Ok(fixture)
}

/// Checks that the declared manifest operation count matches the decoded workload count.
pub(crate) fn check_operation_count(
    capture: &Capture,
    operation: OperationId,
    actual: usize,
) -> Result<(), ReplayError> {
    let expected = capture.operation_count(operation)?;
    let observed = u64::try_from(actual).map_err(|error| ReplayError::new(error.to_string()))?;
    if expected != observed {
        return Err(ReplayError::new(format!(
            "operation expected {expected} calls, capture decoded {observed}"
        )));
    }
    Ok(())
}

/// Captured keys and keyed probes from a real build-139 corpus run.
#[derive(serde::Deserialize)]
pub(crate) struct TablesFixture {
    /// Original table schemas, verified against pinned widths before timing.
    columns: Vec<(Vec<String>, Vec<usize>, String, u32)>,
    /// Captured index keys and lookup probes.
    pub(crate) index: CapturedTableIndex,
}

/// Keys and expected posting replies captured from the reference engine.
#[derive(serde::Deserialize)]
pub(crate) struct CapturedTableIndex {
    /// Input key words for each row.
    pub(crate) keys: Vec<u64>,
    /// Keyed probes and the exact row ordinals returned by build 139.
    pub(crate) probes: Vec<(u64, Vec<u32>)>,
}

/// Builds a `(file: File, word: Number)` shape.
pub(crate) fn file_word_shape() -> Shape {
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

/// Worker factory and the captured input sequence, before any thread-local storage is opened.
pub(crate) type SourceRows<F> = (F, Vec<u64>);
/// Probed key words paired with the captured row ordinals.
type ReferenceProbes = Vec<(u64, Vec<u32>)>;

/// Decode once, retaining the original keys separately from the rows written to the worker.
fn source_with_probes<F>(
    capture: &Capture,
    operation: OperationId,
    factory: F,
) -> Result<(SourceRows<F>, ReferenceProbes), ReplayError>
where
    F: TablesServicePort,
{
    check_operation_count(capture, operation, 1)?;
    let fixture: TablesFixture = decode_capture(capture)?;
    let keys = fixture.index.keys;
    if keys.is_empty() || u32::try_from(keys.len()).is_err() {
        return Err(ReplayError::new(
            "expected a nonempty addressable key column",
        ));
    }
    Ok(((factory, keys), fixture.index.probes))
}

/// Restore the rows alone for operations that do not read indexes.
pub(crate) fn source_rows<F>(
    capture: &Capture,
    operation: OperationId,
    factory: F,
) -> Result<SourceRows<F>, ReplayError>
where
    F: TablesServicePort,
{
    source_with_probes(capture, operation, factory).map(|(source, _)| source)
}

/// Exercise the production worker lifecycle and retain its finished table for independent reading.
pub(crate) fn write_rows<F>((factory, keys): &SourceRows<F>) -> WrittenRows<F>
where
    F: TablesServicePort,
{
    let mut store = factory.worker(WorkerShare(Count::from(1)));
    let step = store.prepare(&file_word_shape());
    let mut writer = store.write(&step, RowCount::from(keys.len()));
    for &key in keys {
        writer.row(&[CellWord::from(1_u64), CellWord::from(key)]);
    }
    (store, writer.finish())
}

/// Prepare a fresh worker with the captured row sequence outside the selected operation.
pub(crate) fn captured_table<F>(
    capture: &Capture,
    operation: OperationId,
    factory: F,
) -> Result<Preparation<WrittenRows<F>, Vec<u64>>, ReplayError>
where
    F: TablesServicePort,
{
    let source = source_rows(capture, operation, factory)?;
    Ok(Preparation {
        prepared: write_rows(&source),
        expected: source.1,
    })
}

/// Check every row of both columns against the capture, independently of its selected probes.
pub(crate) fn verify_rows<R>(expected: &[u64], actual: Option<&R>, checks: &mut OracleChecks)
where
    R: StoredReadServicePort,
{
    verify_file_rows(1_u64, expected, actual, checks);
}

/// Verify an ordered block after remapping the file namespace.
pub(crate) fn verify_file_rows<R>(
    file: u64,
    expected: &[u64],
    actual: Option<&R>,
    checks: &mut OracleChecks,
) where
    R: StoredReadServicePort,
{
    checks.check(
        "file-key-shape",
        actual
            .filter(|table| {
                table.width() == Count::from(2)
                    && table.kind(ColumnNumber::from(0)) == CellKind::File
                    && table.kind(ColumnNumber::from(1)) == CellKind::Number
            })
            .map(|_| ())
            .ok_or_else(|| ReplayError::new("file and key columns required")),
    );
    checks.check(
        "ordered-file-keys",
        actual
            .filter(|table| {
                usize::from(table.rows()) == expected.len()
                    && expected.iter().zip(0_u32..).all(|(&key, row)| {
                        let row = RowNumber::from(row);
                        table.cell(row, ColumnNumber::from(0)) == CellWord::from(file)
                            && table.cell(row, ColumnNumber::from(1)) == CellWord::from(key)
                    })
            })
            .map(|_| ())
            .ok_or_else(|| ReplayError::new("captured rows missing, changed or reordered")),
    );
}

/// Return ordered row lists for the requested keys, preserving repeated and missing probes.
pub(crate) fn postings<R>(reader: &R, probes: &[CellWord]) -> Vec<Vec<RowNumber>>
where
    R: ryo_table::table_read::interface::TableReadServicePort,
{
    probes
        .iter()
        .map(|&key| reader.rows_of(ColumnNumber::from(1), key).0.to_vec())
        .collect()
}

/// Use the stored file for population fixtures and a distinct constant for pack verification.
pub(crate) fn pack_file<S>(state: &mut (S, S::Table), file: u64) -> Result<S::Packed, TableError>
where
    S: PackTablesServicePort,
{
    state.0.pack(
        &state.1,
        CellWord::from(1_u64),
        [
            PackedColumn::Constant(CellWord::from(file)),
            PackedColumn::Original,
        ],
    )
}

/// One populated file with independent keys for hits, misses and repeated lookups.
pub(crate) type PopulationInput<F> = (Worker<F>, PreparedShape<F>, Packed<F>, Vec<CellWord>);
/// Original file order and independently recorded or enumerated postings.
pub(crate) type PopulationOracle = (Vec<u64>, Vec<Vec<RowNumber>>);

/// Restore a packed file and extend the recorded probes with every populated key.
/// The Ruff and VS Code traces only recorded misses.
pub(crate) fn prepare_population<F>(
    capture: &Capture,
    operation: OperationId,
    factory: F,
) -> Result<Preparation<PopulationInput<F>, PopulationOracle>, ReplayError>
where
    F: TablesServicePort,
{
    let (source, probes) = source_with_probes(capture, operation, factory)?;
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

use instrumentation::Instruments;
use ryo_table::row_lookup::types::IndexSpare;
use ryo_table::table::interface::TableServicePort as _;
use ryo_table::tables::interface::TablesServicePort;

/// Keep these timings independent of a particular production pooling policy.
pub(crate) fn stores(kit: impl Instruments) -> impl TablesServicePort + Clone + Send {
    let table = ryo_table::factory::new(kit.clone(), IndexSpare::default());
    ryo_store::factory::new(
        crate::pool::new(kit.clone()),
        table.clone().row_key(),
        table.clone().row_lookup(),
        table,
        kit,
    )
}

/// Prepared state for `TablesReplay`.
pub(crate) struct TablesPrepared<F> {
    /// Store factory parameterized by the replay's measuring adapter.
    pub(crate) stores: F,
    /// Two-column `(file: File, key: Number)` shape.
    pub(crate) shape: Shape,
    /// Captured key words for each row.
    pub(crate) keys: Vec<CellWord>,
    /// Probed key words.
    pub(crate) probes: Vec<CellWord>,
}

/// Output produced by one `TablesReplay` run.
pub(crate) struct TablesObserved {
    /// Total rows read back from the assembled population.
    pub(crate) rows: RowCount,
    /// Matched row lists for each probe in capture order.
    pub(crate) replies: Vec<Vec<RowNumber>>,
    /// Count of distinct sorted keys produced by `WorkerTablesServicePort::each_key`.
    pub(crate) distinct_keys: usize,
}

/// Expected oracle outputs for `TablesReplay`.
#[derive(Eq, PartialEq)]
pub(crate) struct TablesExpected {
    /// Expected row count.
    pub(crate) rows: RowCount,
    /// Expected probe row lists.
    pub(crate) replies: Vec<Vec<RowNumber>>,
    /// Expected distinct key count.
    pub(crate) distinct_keys: usize,
}

/// A filled table with unbuilt per-column indexes. Construction is outside the timed interval.
pub(crate) struct IndexPrepared<F: TablesServicePort> {
    /// Owns the pooled buffers and the injected measuring adapter.
    pub(crate) store: Worker<F>,
    /// Owned table populated with the captured keys during preparation.
    pub(crate) table: Table<F>,
    /// Probe keys in reference order.
    pub(crate) probes: Vec<CellWord>,
}

impl<Owner: ?Sized> ryo_replay::Counterexample<Owner> for TablesExpected {
    fn change(&mut self) -> Result<(), ReplayError> {
        self.distinct_keys ^= 1;
        Ok(())
    }
}

/// Decode keys and independent postings before the timed `TablesReplay` workload.
pub(crate) fn prepare_tables<F>(
    capture: &Capture,
    operation: OperationId,
    kit: F,
) -> Result<Preparation<TablesPrepared<F>, TablesExpected>, ReplayError>
where
    F: TablesServicePort,
{
    let fixture: TablesFixture = decode_capture(capture)?;
    check_operation_count(capture, operation, fixture.index.probes.len())?;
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

/// Decode keys and independent postings before the timed `KeptIndexReplay` workload.
pub(crate) fn prepare_index<F>(
    capture: &Capture,
    operation: OperationId,
    kit: F,
) -> Result<Preparation<IndexPrepared<F>, Vec<Vec<RowNumber>>>, ReplayError>
where
    F: TablesServicePort,
{
    let fixture: TablesFixture = decode_capture(capture)?;
    check_operation_count(capture, operation, fixture.index.probes.len())?;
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

/// Check every captured output of the `TablesReplay` workload.
pub(crate) fn verify_tables(
    expected: &TablesExpected,
    actual: &TablesObserved,
    checks: &mut OracleChecks,
) {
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

/// Check every captured output of the `AnswersReplay` workload.
pub(crate) fn verify_answers(
    expected: &[u64],
    actual: &impl StoredReadServicePort,
    checks: &mut OracleChecks,
) {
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

/// Prepared worker, source, probe key and previous answers.
type MatchInput<F> = (Worker<F>, Table<F>, CellWord, Vec<RowNumber>);

/// Prepare a known hit and stale destination in advance of the matching operation.
pub(crate) fn prepare_match<F>(
    capture: &Capture,
    operation: OperationId,
    kit: F,
) -> Result<Preparation<MatchInput<F>, Vec<RowNumber>>, ReplayError>
where
    F: TablesServicePort,
{
    let source = captured_table(capture, operation, kit)?;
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

/// Compare all file and key cells against captured row order.
pub(crate) fn verify_packed(
    expected: &[u64],
    actual: (Count, [CellKind; 2], Vec<[u64; 2]>),
    checks: &mut OracleChecks,
) {
    checks.check(
        "file-key-shape",
        (actual.0 == Count::from(2) && actual.1 == [CellKind::File, CellKind::Number])
            .then_some(())
            .ok_or_else(|| ReplayError::new("packed file shape changed")),
    );
    checks.check(
        "ordered-file-keys",
        actual
            .2
            .into_iter()
            .eq(expected.iter().map(|&key| [1, key]))
            .then_some(())
            .ok_or_else(|| ReplayError::new("packed rows differ from reference order")),
    );
}

/// The answer publication workload observes one selected phase per run.
pub(crate) trait AnswerPoint {
    /// Captured operation whose timing span is checked.
    const POINT: OperationId;
}

/// Worker, declared schema and keys for the answer writer.
type AnswerInput<F> = (Worker<F>, PreparedShape<F>, Vec<u64>);

/// Bind one capture to the selected answer phase outside the measured operation.
pub(crate) fn prepare_answers<F>(
    capture: &Capture,
    operation: OperationId,
    kit: F,
) -> Result<Preparation<AnswerInput<F>, Vec<u64>>, ReplayError>
where
    F: TablesServicePort,
{
    let (factory, keys) = source_rows(capture, operation, kit)?;
    let mut store = factory.worker(WorkerShare(Count::from(1)));
    let step = store.prepare(&file_word_shape());
    Ok(Preparation {
        expected: keys.clone(),
        prepared: (store, step, keys),
    })
}

/// Record the rows phase of answer publication.
pub(crate) struct AnswerRows;
impl AnswerPoint for AnswerRows {
    const POINT: OperationId = OperationId::new("store.tables.answers");
}

/// Record the reader phase of answer publication.
pub(crate) struct AnswerReader;
impl AnswerPoint for AnswerReader {
    const POINT: OperationId = OperationId::new("store.answer_reader.open");
}

/// Record the writer phase of answer publication.
pub(crate) struct AnswerWriter;
impl AnswerPoint for AnswerWriter {
    const POINT: OperationId = OperationId::new("store.answer_writer.open");
}
