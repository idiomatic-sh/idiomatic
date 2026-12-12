//! Register store replays across the four-corpus matrix and Divan growth workloads.

/// Replay cases and growth workloads for `column_pool` and `tables`.
mod suites;

use divan::Bencher;
use ryo_replay::benches as paired;
use ryo_replay::{ReplayError, Suite};
use std::io::{self, Write as _};
use std::process::{Command, Stdio};
use suites::{column_pool, tables};

/// The measurement operations present in a complete growth run.
const OPERATIONS: [&str; 3] = [
    "column_pool/round",
    "tables/write_and_release",
    "tables/read_keep_and_finish",
];

/// Base size for synthetic growth arms (`SIZE` and `4 * SIZE`); `64` matches `tests.tsv:31`.
const SIZE: u32 = 64;

/// Replay both store services across the standard four-corpus matrix.
fn replay() -> Result<(), ReplayError> {
    let subject_dir =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tables");
    let mut suite = Suite::from_env(io::stdout())?;
    suite.run_corpus_matrix::<column_pool::ColumnPoolReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<column_pool::RetainedPoolReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<tables::KeptIndexReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<tables::TablesReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<tables::PackReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<tables::ShortPackReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<tables::WorkerReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<tables::FinishReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<tables::AssembleReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<tables::MaterializeReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<tables::PostingsReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<tables::transformations::DistinctReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<tables::transformations::TranslateReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<tables::PrepareReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<tables::transformations::AnswersReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<tables::transformations::ReceiveReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<tables::OwnedReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<tables::EncoderReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<tables::transformations::MatchReplay>(&subject_dir)?;
    suite.finish()
}

/// Time thread-local size-class column pool list/take/give reuse.
#[divan::bench(name = "column_pool/round", args = [SIZE, 4 * SIZE])]
fn bench_pool_round(bencher: Bencher<'_, '_>, count: u32) {
    column_pool::pool_round(bencher, count);
}

/// Time pooled table write, finish, read and release.
#[divan::bench(name = "tables/write_and_release", args = [SIZE, 4 * SIZE])]
fn bench_write_and_release(bencher: Bencher<'_, '_>, count: u32) {
    tables::write_and_release(bencher, count);
}

/// Time two workers x 50 files x `words` words retain, pack, assemble and join (`tests.tsv:31`).
#[divan::bench(name = "tables/read_keep_and_finish", args = [SIZE, 4 * SIZE])]
fn bench_read_keep_and_finish(bencher: Bencher<'_, '_>, count: u32) {
    tables::read_keep_and_finish(bencher, count);
}

/// Captures the standard Divan report without wrapping a second clock around measured work.
fn divan_report(program: &std::path::Path, samples: u32) -> io::Result<String> {
    let child = Command::new(program)
        .arg("--divan-samples")
        .arg(samples.to_string())
        .stderr(Stdio::inherit())
        .output()?;
    if !child.status.success() {
        return Err(io::Error::other(format!(
            "{} failed: {}",
            program.display(),
            child.status
        )));
    }
    String::from_utf8(child.stdout).map_err(io::Error::other)
}

/// Print both the Divan table and its per-element scaling costs.
fn measure(samples: u32) -> io::Result<()> {
    let table = divan_report(&std::env::current_exe()?, samples)?;
    let mut output = io::stdout().lock();
    output.write_all(table.as_bytes())?;
    ryo_replay::report::write(&OPERATIONS, &table, SIZE, &mut output)
}

/// Run the four-corpus replay matrix and paired Divan growth report by default.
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
            let reference = std::path::Path::new(reference).canonicalize()?;
            if reference == program {
                return Err(io::Error::other("choose a separate reference bench"));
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
            return Err(io::Error::other(
                "--compare-growth needs one reference bench path",
            ));
        }
        [flag, count] if flag == "--sample-count" => {
            measure(count.parse::<u32>().map_err(io::Error::other)?)?;
        }
        [] => {
            let cases = replay().map_err(io::Error::other);
            let measurements = measure(3);
            cases.and(measurements)?;
        }
        [flag, ..] if matches!(flag.as_str(), "--case" | "--list" | "--samples") => {
            replay().map_err(io::Error::other)?;
        }
        _ => divan::main(),
    }
    Ok(())
}
