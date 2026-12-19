//! Register store replays across the four-corpus matrix and Divan growth workloads.

use column_pool::{ColumnPoolReplay, RetainedPoolReplay};
use divan::{Bencher, Divan};
use io::{Error, Result as IoResult};
use ryo_replay::{ReplayError, Suite, benches as paired};
use std::io::{self, Write as _};
use std::path::Path;
use std::process::{Command, Stdio};
use suites::column_pool;
#[path = "../tests/support/column_pool/factory.rs"]
mod factory;
/// Replay cases and growth workloads for `column_pool` .
mod suites;

/// Prescribed pool growth workload.
const OPERATIONS: [&str; 1] = ["column_pool/round"];
/// Base size for synthetic growth arms (`SIZE` and `4 * SIZE`); `64` matches `tests.tsv:31`.
const SIZE: u32 = 64;

/// Replay both pool operations across the standard four-corpus matrix.
fn replay() -> Result<(), ReplayError> {
    let subject_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/column_pool");
    let mut suite = Suite::from_env(io::stdout())?;
    suite.run_corpus_matrix_with::<ColumnPoolReplay, _>(
        &subject_dir,
        ryo_column_pool::factory::new,
    )?;
    suite.run_corpus_matrix_with::<RetainedPoolReplay, _>(
        &subject_dir,
        ryo_column_pool::factory::new,
    )?;
    suite.finish()
}
/// Time thread-local size-class column pool list/take/give reuse.
#[divan::bench(name = "column_pool/round", args = [SIZE, 4 * SIZE])]
fn bench_pool_round(bencher: Bencher<'_, '_>, count: u32) {
    column_pool::pool_round(bencher, count);
}

/// Captures the standard Divan report without wrapping a second clock around measured work.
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

/// Print both the Divan table and its per-element scaling costs.
fn measure(samples: u32) -> IoResult<()> {
    let table = divan_report(&std::env::current_exe()?, samples)?;
    let mut output = io::stdout().lock();
    output.write_all(table.as_bytes())?;
    ryo_replay::report::write(&OPERATIONS, &table, SIZE, &mut output)
}

/// Run the four-corpus replay matrix and paired Divan growth report by default.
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
