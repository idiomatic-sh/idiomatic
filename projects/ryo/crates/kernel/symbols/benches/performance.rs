//! Run the selected production dictionary workload.
use divan::Divan;
use history::{HistoryReplay, PublishReplay};
use intern::{InsertReplay, InternReplay};
use io::{Error, Result as IoResult};
use lookup::{FindReplay, LookupReplay};
use ryo_replay::{ReplayError, Suite, benches as paired};
use std::io::{self, Write as _};
use std::path::Path;
use std::process::{Command, Stdio};
use suites::{history, intern, lookup};
/// Register each service subject under its native benchmark module.
mod suites;

/// Smaller size for the independent two-size growth checks.
const SIZE: u32 = 256;

/// Growth report keys for this package.
const SUBJECTS: &[&str] = &[
    "intern",
    "reserve",
    "intern_all",
    "count",
    "find",
    "text",
    "layer",
    "same",
    "base",
    "clear",
    "freeze",
    "seeded",
    "share",
    "retained_shares",
    "shared_seed_workers",
    "single_child_layers",
];

/// Register growth cases at the top level so each result has the same stable report key.
macro_rules! growth_cases {
    ($module:ident => $($case:ident),+ $(,)?) => {
        $(
            #[divan::bench(args = [SIZE, 4 * SIZE])]
            fn $case(bencher: divan::Bencher<'_, '_>, size: u32) {
                $module::$case(bencher, size);
            }
        )+
    };
}

growth_cases!(intern => intern, reserve, intern_all, base, layer, clear, freeze, share, seeded);
growth_cases!(history => retained_shares, shared_seed_workers, single_child_layers);
growth_cases!(lookup => count, find, text, same);

/// Use the dev runner's common parser to price the existing N/4N growth checks.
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
fn growth(samples: u32) -> IoResult<()> {
    let table = divan_report(&std::env::current_exe()?, samples)?;
    let mut output = io::stdout().lock();
    output.write_all(table.as_bytes())?;
    ryo_replay::report::write(SUBJECTS, &table, SIZE, &mut output)
}

/// Run the selected captured cases across the standard four-corpus matrix.
fn replay() -> Result<(), ReplayError> {
    let subject_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/intern");
    let mut suite = Suite::from_env(io::stdout())?;
    suite.run_corpus_matrix_with::<InternReplay, _>(&subject_dir, ryo_symbols::factory::new)?;
    suite.run_corpus_matrix_with::<LookupReplay, _>(&subject_dir, ryo_symbols::factory::new)?;
    suite.run_corpus_matrix_with::<HistoryReplay, _>(&subject_dir, ryo_symbols::factory::new)?;
    suite.run_corpus_matrix_with::<InsertReplay, _>(&subject_dir, |kit| {
        ryo_symbols::factory::new(kit.at_point("symbols.intern"))
    })?;
    suite.run_corpus_matrix_with::<FindReplay, _>(&subject_dir, |kit| {
        ryo_symbols::factory::new(kit.at_point("symbols.find"))
    })?;
    suite.run_corpus_matrix_with::<PublishReplay, _>(&subject_dir, |kit| {
        ryo_symbols::factory::new(kit.at_point("symbols.history.publish"))
    })?;
    suite.finish()
}

fn main() -> IoResult<()> {
    let args: Vec<_> = std::env::args()
        .skip(1)
        .filter(|arg| arg != "--bench")
        .collect();
    match args.as_slice() {
        [flag, count] if flag == "--divan-samples" => {
            Divan::default()
                .sample_count(count.parse::<u32>().map_err(Error::other)?)
                .run_benches();
        }
        [flag] if flag == "--stock-worker" => {
            paired::worker::run(SUBJECTS, SIZE, env!("CARGO_CRATE_NAME"), io::stdin().lock())?;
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
            paired::comparison::qualify(SUBJECTS, SIZE, &reference, &program, &receipt)?;
        }
        [flag, ..] if flag == "--compare-growth" || flag.starts_with("--compare-growth=") => {
            return Err(Error::other(
                "--compare-growth needs one reference bench path",
            ));
        }
        [flag, count] if flag == "--sample-count" => {
            growth(count.parse::<u32>().map_err(Error::other)?)?;
        }
        [] => {
            let cases = replay().map_err(Error::other);
            let measurements = growth(3);
            cases.and(measurements)?;
        }
        _ => replay().map_err(Error::other)?,
    }
    Ok(())
}
