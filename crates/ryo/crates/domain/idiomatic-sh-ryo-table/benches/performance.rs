//! Register the table benchmarks at their public Divan paths and run paired reports.

mod suites {
    pub(crate) mod row_key;
    pub(crate) mod row_lookup;
    pub(crate) mod table;
}
use suites::{row_key, row_lookup, table};

/// The measurement operations present in a complete run.
const OPERATIONS: [&str; 9] = [
    "shape/from",
    "shape/columns",
    "shape/clone",
    "word_map/new",
    "word_map/own",
    "word_map/run_word",
    "column_index/build",
    "column_index/get",
    "inline_key/of",
];

use divan::Bencher;
use ryo_replay::{Capture, ReplayError, Suite};

fn fixture<T>(capture: &Capture) -> Result<T, ReplayError>
where
    T: serde::de::DeserializeOwned,
{
    let bytes = capture
        .file("django-index.bin")?
        .strip_prefix(b"RYOREPL1")
        .ok_or_else(|| ReplayError::new("unknown Django capture version"))?;
    serde_json::from_slice(bytes).map_err(|e| ReplayError::new(e.to_string()))
}

/// Reject a truncated or extended capture before timing the advertised batch.
fn check_count(
    capture: &Capture,
    operation: ryo_replay::OperationId,
    actual: usize,
) -> Result<(), ReplayError> {
    let expected = capture.operation_count(operation)?;
    if usize::try_from(expected) != Ok(actual) {
        return Err(ReplayError::new(format!(
            "expected {expected} operations, capture contains {actual}"
        )));
    }
    Ok(())
}

fn replay() -> Result<(), ReplayError> {
    let case_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/row_lookup/django-index");
    let manifest = Capture::manifest(&case_dir);
    let mut suite = Suite::from_env(std::io::stdout())?;
    suite.run::<row_lookup::FromKeysReplay>(&manifest)?;
    suite.run::<row_lookup::GetReplay>(&manifest)?;
    suite.run::<row_key::FromCellsReplay>(&manifest)?;
    suite.run::<table::ColumnNumberReplay>(&manifest)?;
    suite.finish()
}

use std::io::{self, Write as _};
use std::process::{Command, Stdio};

/// Number of columns, words or rows in the smaller input.
const SIZE: u32 = 256;

/// Transfer the prepared column list into the shared shape.
#[divan::bench(name = "shape/from", args = [SIZE, 4 * SIZE])]
fn shape_from(bencher: Bencher<'_, '_>, count: u32) {
    table::elapsed::shape_from(bencher, count);
}

/// Read the columns and find the last name in a schema of this width.
#[divan::bench(name = "shape/columns", args = [SIZE, 4 * SIZE])]
fn shape_columns(bencher: Bencher<'_, '_>, count: u32) {
    table::elapsed::shape_columns(bencher, count);
}

/// Share a prepared schema once per consumer.
#[divan::bench(name = "shape/clone", args = [SIZE, 4 * SIZE])]
fn shape_clone(bencher: Bencher<'_, '_>, count: u32) {
    table::elapsed::shape_clone(bencher, count);
}

/// Reserve a mapping for each word and snapshot its prefix.
#[divan::bench(name = "word_map/new", args = [SIZE, 4 * SIZE])]
fn word_map_new(bencher: Bencher<'_, '_>, count: u32) {
    table::elapsed::word_map_new(bencher, count);
}

/// Add a contiguous file-owned suffix.
#[divan::bench(name = "word_map/own", args = [SIZE, 4 * SIZE])]
fn word_map_own(bencher: Bencher<'_, '_>, count: u32) {
    table::elapsed::word_map_own(bencher, count);
}

/// Translate each file id with its already prepared map.
#[divan::bench(name = "word_map/run_word", args = [SIZE, 4 * SIZE])]
fn word_map_run_word(bencher: Bencher<'_, '_>, count: u32) {
    table::elapsed::word_map_run_word(bencher, count);
}

/// Build from a row callback and from a prepared batch of keys in the holder's spare.
#[divan::bench(name = "column_index/build", args = [SIZE, 4 * SIZE])]
fn column_index_build(bencher: Bencher<'_, '_>, count: u32) {
    row_lookup::elapsed::column_index_build(bencher, count);
}

/// Borrow the matching rows for every key.
#[divan::bench(name = "column_index/get", args = [SIZE, 4 * SIZE])]
fn column_index_get(bencher: Bencher<'_, '_>, count: u32) {
    row_lookup::elapsed::column_index_get(bencher, count);
}

/// Make, borrow, compare and hash a key for each row.
#[divan::bench(name = "inline_key/of", args = [SIZE, 4 * SIZE])]
fn inline_key_of(bencher: Bencher<'_, '_>, count: u32) {
    row_key::elapsed::inline_key_of(bencher, count);
}

/// Captures the standard Divan report without putting a second clock around the measured work.
fn measure(samples: u32) -> io::Result<()> {
    let child = Command::new(std::env::current_exe()?)
        .arg("--divan-samples")
        .arg(samples.to_string())
        .stderr(Stdio::inherit())
        .output()?;
    let mut output = io::stdout().lock();
    output.write_all(&child.stdout)?;
    if !child.status.success() {
        return Err(io::Error::other(child.status.to_string()));
    }
    let table = str::from_utf8(&child.stdout).map_err(io::Error::other)?;
    ryo_replay::report::write(&OPERATIONS, table, SIZE, &mut output)
}

/// Run the paired report by default and leave Divan’s other options available.
fn main() -> io::Result<()> {
    let args: Vec<_> = std::env::args()
        .skip(1)
        .filter(|arg| arg != "--bench")
        .collect();
    match args.as_slice() {
        [flag, count] if flag == "--divan-samples" => {
            let samples = count.parse::<u32>().map_err(io::Error::other)?;
            divan::Divan::default().sample_count(samples).run_benches();
        }
        [flag, count] if flag == "--sample-count" => {
            measure(count.parse::<u32>().map_err(io::Error::other)?)?;
        }
        [] => {
            replay().map_err(io::Error::other)?;
            measure(3)?;
        }
        [f, ..] if matches!(f.as_str(), "--case" | "--list" | "--samples") => {
            replay().map_err(io::Error::other)?;
        }
        _ => divan::main(),
    }
    Ok(())
}
