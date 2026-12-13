//! Pinned store capture, worker setup and independent row verification.
use ryo_replay::{Capture, ComponentKit, OperationId, OracleChecks, Preparation, ReplayError};
use ryo_store::{ColumnPoolService, PackedTable};
use ryo_table::{
    CellKind, CellWord, ColumnNumber, Count, PackTables as _, PackedColumn, RowCount, RowNumber,
    Shape, ShapeColumn, StoreFactory as _, StoredRead, TableError, TableWrite as _, Tables as _,
    WorkerShare,
};

/// A worker together with its independently readable table.
type WrittenRows = (
    BuiltStore<ColumnPoolService<ComponentKit>, ComponentKit>,
    <BuiltStore<ColumnPoolService<ComponentKit>, ComponentKit> as ryo_table::PackTables>::Table,
);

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
pub(crate) type SourceRows = (
    TestFactory<ColumnPoolService<ComponentKit>, ComponentKit>,
    Vec<u64>,
);

/// Probed key words paired with the captured row ordinals.
type ReferenceProbes = Vec<(u64, Vec<u32>)>;

/// Decode once, retaining the original keys separately from the rows written to the worker.
fn source_with_probes(
    capture: &Capture,
    operation: OperationId,
    kit: ComponentKit,
) -> Result<(SourceRows, ReferenceProbes), ReplayError> {
    check_operation_count(capture, operation, 1)?;
    let fixture: TablesFixture = decode_capture(capture)?;
    let keys = fixture.index.keys;
    if keys.is_empty() || u32::try_from(keys.len()).is_err() {
        return Err(ReplayError::new(
            "expected a nonempty addressable key column",
        ));
    }
    Ok((
        (
            crate::worker_builder::stores(ColumnPoolService::new(kit.clone()), kit),
            keys,
        ),
        fixture.index.probes,
    ))
}

/// Restore the rows alone for operations that do not read indexes.
pub(crate) fn source_rows(
    capture: &Capture,
    operation: OperationId,
    kit: ComponentKit,
) -> Result<SourceRows, ReplayError> {
    source_with_probes(capture, operation, kit).map(|(source, _)| source)
}

/// Exercise the production worker lifecycle and retain its finished table for independent reading.
pub(crate) fn write_rows((factory, keys): &SourceRows) -> WrittenRows {
    let mut store = factory.worker(WorkerShare(Count::from(1)));
    let step = store.prepare(&file_word_shape());
    let mut writer = store.write(&step, RowCount::from(keys.len()));
    for &key in keys {
        writer.row(&[CellWord::from(1_u64), CellWord::from(key)]);
    }
    (store, writer.finish())
}

/// Prepare a fresh worker with the captured row sequence outside the selected operation.
pub(crate) fn captured_table(
    capture: &Capture,
    operation: OperationId,
    kit: ComponentKit,
) -> Result<Preparation<WrittenRows, Vec<u64>>, ReplayError> {
    let source = source_rows(capture, operation, kit)?;
    Ok(Preparation {
        prepared: write_rows(&source),
        expected: source.1,
    })
}

/// Check every row of both columns against the capture, independently of its selected probes.
pub(crate) fn verify_rows<R>(expected: &[u64], actual: Option<&R>, checks: &mut OracleChecks)
where
    R: StoredRead,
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
    R: StoredRead,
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
    R: ryo_table::TableRead,
{
    probes
        .iter()
        .map(|&key| reader.rows_of(ColumnNumber::from(1), key).0.to_vec())
        .collect()
}

/// Use the stored file for population fixtures and a distinct constant for pack verification.
pub(crate) fn pack_file(state: &mut WrittenRows, file: u64) -> Result<PackedTable, TableError> {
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
pub(crate) type PopulationInput = (
    BuiltStore<ColumnPoolService<ComponentKit>, ComponentKit>,
    ryo_store::PreparedShape,
    PackedTable,
    Vec<CellWord>,
);
/// Original file order and independently recorded or enumerated postings.
pub(crate) type PopulationOracle = (Vec<u64>, Vec<Vec<RowNumber>>);

/// Restore a packed file and extend the recorded probes with every populated key.
/// The Ruff and VS Code traces only recorded misses.
pub(crate) fn prepare_population(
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

/// Factory for the selected test pool and recorder.
type TestFactory<P, I> = ryo_store::Stores<P, I, crate::worker_builder::TableWorker<I>>;
/// Concrete worker opened by the fixture.
type BuiltStore<P, I> = <TestFactory<P, I> as ryo_table::StoreFactory>::Store;
