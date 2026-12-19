//! Register the table benchmarks at their public Divan paths and run paired reports.

use divan::{Bencher, Divan};
use io::{Error, Result as IoResult};
use row_key::{FirstRowsReplay, FromCellsReplay};
use row_lookup::{BuildReplay, GetReplay};
use ryo_replay::{Capture, ReplayError, Suite, benches as paired};
use std::io::{self, Write as _};
use std::path::Path;
use std::process::{Command, Stdio};
use suites::{row_key, row_lookup, table};
use table::{ColumnNumberReplay, TranslateReplay};
/// Replay cases and growth inputs for each table service.
mod suites;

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

/// Replay each table service across the standard four-corpus matrix.
fn replay() -> Result<(), ReplayError> {
    let subject_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/row_lookup");
    let mut suite = Suite::from_env(io::stdout())?;
    suite.run_corpus_matrix::<BuildReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<GetReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<FromCellsReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<ColumnNumberReplay>(&subject_dir)?;
    suite.run::<TranslateReplay>(&Capture::manifest(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/table/word-translation"),
    ))?;
    suite.run_corpus_matrix::<FirstRowsReplay>(&subject_dir)?;
    suite.finish()
}

/// Number of columns, words or rows in the smaller input.
const SIZE: u32 = 256;

/// Transfer the prepared column list into the shared shape.
#[divan::bench(name = "shape/from", args = [SIZE, 4 * SIZE])]
fn shape_from(bencher: Bencher<'_, '_>, count: u32) {
    table::shape_from(bencher, count);
}

/// Read the columns and find the last name in a schema of this width.
#[divan::bench(name = "shape/columns", args = [SIZE, 4 * SIZE])]
fn shape_columns(bencher: Bencher<'_, '_>, count: u32) {
    table::shape_columns(bencher, count);
}

/// Share a prepared schema once per consumer.
#[divan::bench(name = "shape/clone", args = [SIZE, 4 * SIZE])]
fn shape_clone(bencher: Bencher<'_, '_>, count: u32) {
    table::shape_clone(bencher, count);
}

/// Reserve a mapping for each word and snapshot its prefix.
#[divan::bench(name = "word_map/new", args = [SIZE, 4 * SIZE])]
fn word_map_new(bencher: Bencher<'_, '_>, count: u32) {
    table::word_map_new(bencher, count);
}

/// Add a contiguous file-owned suffix.
#[divan::bench(name = "word_map/own", args = [SIZE, 4 * SIZE])]
fn word_map_own(bencher: Bencher<'_, '_>, count: u32) {
    table::word_map_own(bencher, count);
}

/// Translate each file id with its already prepared map.
#[divan::bench(name = "word_map/run_word", args = [SIZE, 4 * SIZE])]
fn word_map_run_word(bencher: Bencher<'_, '_>, count: u32) {
    table::word_map_run_word(bencher, count);
}

/// Build dense and composite postings from generated keys in the holder's spare.
#[divan::bench(name = "column_index/build", args = [SIZE, 4 * SIZE])]
fn column_index_build(bencher: Bencher<'_, '_>, count: u32) {
    row_lookup::column_index_build(bencher, count);
}

/// Borrow the matching rows for every key.
#[divan::bench(name = "column_index/get", args = [SIZE, 4 * SIZE])]
fn column_index_get(bencher: Bencher<'_, '_>, count: u32) {
    row_lookup::column_index_get(bencher, count);
}

/// Make, borrow, compare and hash a key for each row.
#[divan::bench(name = "inline_key/of", args = [SIZE, 4 * SIZE])]
fn inline_key_of(bencher: Bencher<'_, '_>, count: u32) {
    row_key::inline_key_of(bencher, count);
}

/// Captures the standard Divan report without putting a second clock around the measured work.
fn divan_report(program: &Path, samples: u32) -> IoResult<String> {
    let child = Command::new(program)
        .arg("--divan-samples")
        .arg(samples.to_string())
        .stderr(Stdio::inherit())
        .output()?;
    if !child.status.success() {
        return Err(Error::other(format!(
            "{} failed: {}",
            program.display(),
            child.status
        )));
    }
    String::from_utf8(child.stdout).map_err(Error::other)
}

/// Print both the original Divan table and its per-element costs.
fn measure(samples: u32) -> IoResult<()> {
    let table = divan_report(&std::env::current_exe()?, samples)?;
    let mut output = io::stdout().lock();
    output.write_all(table.as_bytes())?;
    ryo_replay::report::write(&OPERATIONS, &table, SIZE, &mut output)
}

/// Run the paired report by default and leave Divan’s other options available.
fn main() -> IoResult<()> {
    let args: Vec<_> = std::env::args()
        .skip(1)
        .filter(|arg| arg != "--bench")
        .collect();
    match args.as_slice() {
        [flag, count] if flag == "--divan-samples" => {
            let samples = count.parse::<u32>().map_err(Error::other)?;
            Divan::default().sample_count(samples).run_benches();
        }
        [flag] if flag == "--stock-worker" => {
            paired::worker::run(
                &OPERATIONS,
                SIZE,
                env!("CARGO_CRATE_NAME"),
                io::stdin().lock(),
            )?;
        }
        [flag, reference] if flag == "--compare-growth" => {
            let program = std::env::current_exe()?.canonicalize()?;
            let reference = Path::new(reference).canonicalize()?;
            if reference == program {
                return Err(Error::other("choose a separate reference bench"));
            }
            writeln!(
                io::stdout().lock(),
                "package={} reference={} candidate={}",
                env!("CARGO_PKG_NAME"),
                reference.display(),
                program.display()
            )?;
            let receipt = paired::comparison::receipt_directory()?;
            writeln!(
                io::stdout(),
                "Native observation directory: {}",
                receipt.display()
            )?;
            paired::comparison::qualify(&OPERATIONS, SIZE, &reference, &program, &receipt)?;
        }
        [flag, ..] if flag == "--compare-growth" || flag.starts_with("--compare-growth=") => {
            return Err(Error::other(
                "--compare-growth needs one reference bench path",
            ));
        }
        [flag, count] if flag == "--sample-count" => {
            measure(count.parse::<u32>().map_err(Error::other)?)?;
        }
        [] => {
            let cases = replay().map_err(Error::other);
            let measurements = measure(3);
            cases.and(measurements)?;
        }
        _ if ryo_replay::selected_from_args(&args) => {
            replay().map_err(Error::other)?;
        }
        _ => divan::main(),
    }
    Ok(())
}
