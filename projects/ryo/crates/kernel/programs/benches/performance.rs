//! Growth and multi-corpus replay benchmark runner for `ryo_programs`.

/// Construct replay fixtures and verify the independent oracles.
mod fixtures;
/// Isolated benchmark and replay suites per concept.
mod suites;

use std::io::{self, Write as _};
use std::path::Path;
use std::process::{Command, Stdio};
use suites::load::BASE_RULES;

/// Public growth benchmark subjects reported at `N = 64` and `4N = 256`.
const SUBJECTS: &[&str] = &["load_rules", "bind_rules"];

/// Measure `LoadServicePort::load` at both growth sizes.
#[divan::bench(args = [BASE_RULES, 4 * BASE_RULES])]
fn load_rules(bencher: divan::Bencher<'_, '_>, size: u32) {
    let measured = suites::load::load_rules(bencher, size);
    assert!(
        measured.is_ok(),
        "could not measure load_rules at {size} rules: {measured:?}"
    );
}

/// Measure `BindServicePort::bind` at both growth sizes.
#[divan::bench(args = [BASE_RULES, 4 * BASE_RULES])]
fn bind_rules(bencher: divan::Bencher<'_, '_>, size: u32) {
    let measured = suites::bind::bind_rules(bencher, size);
    assert!(
        measured.is_ok(),
        "could not measure bind_rules at {size} rules: {measured:?}"
    );
}

/// Run `programs.load` and `programs.bind` replay across the standard four-corpus matrix.
fn replay() -> Result<(), ryo_replay::ReplayError> {
    let subject_dir = fixtures::subject_dir();
    let mut suite = ryo_replay::Suite::from_env(io::stdout())?;
    suite.run_corpus_matrix_with::<suites::selection::SelectionReplay<_>, _>(
        &subject_dir,
        |kit| suites::selection::prepare_loader(&kit),
    )?;
    suite.run_corpus_matrix_with::<suites::load::LoadReplay<_>, _>(
        &subject_dir,
        fixtures::build_loader,
    )?;
    suite.run_corpus_matrix_with::<suites::bind::BindReplay<suites::bind::FullBind, _>, _>(
        &subject_dir,
        |kit| {
            suites::bind::build_binder(<suites::bind::FullBind as suites::bind::BindTarget>::kit(
                kit,
            ))
        },
    )?;
    suite.run_corpus_matrix_with::<suites::snapshot::SnapshotReplay<_, _>, _>(
        &subject_dir,
        |kit| suites::snapshot::snapshots(&kit),
    )?;
    suite.run_corpus_matrix_with::<suites::load::LoadStageReplay<suites::load::ParsePacks, _>, _>(
        &subject_dir,
        |kit| {
            fixtures::build_loader(
                kit.at_point(<suites::load::ParsePacks as suites::load::LoadTarget>::POINT),
            )
        },
    )?;
    suite.run_corpus_matrix_with::<suites::load::LoadStageReplay<suites::load::Assemble, _>, _>(
        &subject_dir,
        |kit| {
            fixtures::build_loader(
                kit.at_point(<suites::load::Assemble as suites::load::LoadTarget>::POINT),
            )
        },
    )?;
    suite.run_corpus_matrix_with::<suites::load::LoadStageReplay<suites::load::AdmitCandidates,_>,_>(&subject_dir,|kit| fixtures::build_loader(kit.at_point(<suites::load::AdmitCandidates as suites::load::LoadTarget>::POINT)))?;
    suite.run_corpus_matrix_with::<suites::bind::BindReplay<suites::bind::PublishBindings, _>, _>(
        &subject_dir,
        |kit| {
            suites::bind::build_binder(
                <suites::bind::PublishBindings as suites::bind::BindTarget>::kit(kit),
            )
        },
    )?;
    suite
        .run_corpus_matrix_with::<suites::bind::BindReplay<suites::bind::ClassifyBindings, _>, _>(
            &subject_dir,
            |kit| {
                suites::bind::build_binder(
                    <suites::bind::ClassifyBindings as suites::bind::BindTarget>::kit(kit),
                )
            },
        )?;
    suite.finish()
}

/// Run the growth kernel in a child process and return its Divan table.
fn divan_report(program: &Path, samples: u32) -> io::Result<String> {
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

/// Print both the Divan report and per-element growth lines.
fn growth(samples: u32) -> io::Result<()> {
    let table = divan_report(&std::env::current_exe()?, samples)?;
    let mut output = io::stdout().lock();
    output.write_all(table.as_bytes())?;
    ryo_replay::report::write(SUBJECTS, &table, BASE_RULES, &mut output)
}

fn main() -> io::Result<()> {
    let args: Vec<_> = std::env::args()
        .skip(1)
        .filter(|arg| arg != "--bench")
        .collect();
    match args.as_slice() {
        [flag, count] if flag == "--divan-samples" => {
            divan::Divan::default()
                .sample_count(count.parse::<u32>().map_err(io::Error::other)?)
                .run_benches();
        }
        [flag] if flag == "--stock-worker" => {
            ryo_replay::benches::worker::run(
                SUBJECTS,
                BASE_RULES,
                env!("CARGO_CRATE_NAME"),
                io::stdin().lock(),
            )?;
        }
        [flag, count] if flag == "--growth" || flag == "--sample-count" => {
            growth(count.parse::<u32>().map_err(io::Error::other)?)?;
        }
        [] => {
            let cases = replay().map_err(io::Error::other);
            let measurements = growth(3_u32);
            cases.and(measurements)?;
        }
        _ => replay().map_err(io::Error::other)?,
    }
    Ok(())
}
