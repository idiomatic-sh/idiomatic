//! Pinned store capture, worker setup and independent row verification.
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayError};

use ryo_table::stored_read::interface::StoredReadServicePort;
use ryo_table::table::errors::TableError;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::ColumnNumber;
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
pub(crate) type Worker<F> = <F as TablesServicePort>::Store;
/// Worker-owned table retained for the operation.
pub(crate) type Table<F> = <Worker<F> as PackTablesServicePort>::Table;
/// Packed table that can leave its worker.
pub(crate) type Packed<F> = <Worker<F> as PackTablesServicePort>::Packed;
/// Prepared shape bound to a worker.
pub(crate) type PreparedShape<F> = <Worker<F> as WorkerTablesServicePort>::Prepared;
/// A worker together with its independently readable table.
pub(crate) type WrittenRows<F> = (Worker<F>, Table<F>);

/// Magic prefix guarding `RYOREPL1` capture payloads.
const MAGIC: &[u8; 8] = b"RYOREPL1";

/// Decodes a `RYOREPL1` structured capture payload from `capture`.
pub(crate) fn decode_capture<T>(capture: &Capture) -> Result<T, ReplayError>
where
    T: serde::de::DeserializeOwned,
{
    let bytes = capture.file("capture.bin")?;
    let body = bytes
        .strip_prefix(MAGIC)
        .ok_or_else(|| ReplayError::new("capture payload missing RYOREPL1 magic"))?;
    serde_json::from_slice(body)
        .map_err(|error| ReplayError::new(format!("invalid capture payload: {error}")))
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
