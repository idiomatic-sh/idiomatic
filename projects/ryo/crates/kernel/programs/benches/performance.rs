//! Growth and multi-corpus replay benchmark runner for `ryo_programs`.
use divan::Bencher;
use divan::Divan;
use ryo_replay::ReplayError;
use ryo_replay::Suite;
use std::io;
use std::io::Error;
use std::io::Result as IoResult;
use std::io::Write as _;
use std::path::Path;
use std::process::Command;
use std::process::Stdio;
use suites::bind::BindReplay;
use suites::bind::BindTarget;
use suites::bind::ClassifyBindings;
use suites::bind::FullBind;
use suites::bind::PublishBindings;
use suites::load::AdmitCandidates;
use suites::load::Assemble;
use suites::load::BASE_RULES;
use suites::load::LoadReplay;
use suites::load::LoadStageReplay;
use suites::load::LoadTarget;
use suites::load::ParsePacks;
use suites::program_snapshot::SnapshotReplay;

/// Construct replay fixtures and verify the independent oracles.
mod fixtures;
/// Isolated benchmark and replay suites per concept.
mod suites;

/// Public growth benchmark subjects reported at `N = 64` and `4N = 256`.
const SUBJECTS: &[&str] = &["load_rules", "bind_rules"];

/// Measure `LoadServicePort::load` at both growth sizes.
#[divan::bench(args = [BASE_RULES, 4 * BASE_RULES])]
fn load_rules(bencher: Bencher<'_, '_>, size: u32) {
    let measured = suites::load::load_rules(bencher, size);
    assert!(
        measured.is_ok(),
        "could not measure load_rules at {size} rules: {measured:?}"
    );
}

/// Measure `BindServicePort::bind` at both growth sizes.
#[divan::bench(args = [BASE_RULES, 4 * BASE_RULES])]
fn bind_rules(bencher: Bencher<'_, '_>, size: u32) {
    let measured = suites::bind::bind_rules(bencher, size);
    assert!(
        measured.is_ok(),
        "could not measure bind_rules at {size} rules: {measured:?}"
    );
}

/// Run `programs.load` and `programs.bind` replay across the standard four-corpus matrix.
fn replay() -> Result<(), ReplayError> {
    let subject_dir = fixtures::subject_dir();
    let mut suite = Suite::from_env(io::stdout())?;
    suites::selection::register(&mut suite, &subject_dir)?;
    suite
        .run_corpus_matrix_with::<LoadReplay<_>, _>(&subject_dir, suites::load::measured_loader)?;
    suite.run_corpus_matrix_with::<BindReplay<FullBind, _>, _>(&subject_dir, |kit| {
        suites::bind::build_binder(<FullBind as BindTarget>::kit(kit))
    })?;
    suite.run_corpus_matrix_with::<SnapshotReplay<_, _>, _>(&subject_dir, |kit| {
        suites::program_snapshot::snapshots(&kit)
    })?;
    suite.run_corpus_matrix_with::<LoadStageReplay<ParsePacks, _>, _>(&subject_dir, |kit| {
        fixtures::build_loader(kit.at_point(<ParsePacks as LoadTarget>::POINT))
    })?;
    suite.run_corpus_matrix_with::<LoadStageReplay<Assemble, _>, _>(&subject_dir, |kit| {
        fixtures::build_loader(kit.at_point(<Assemble as LoadTarget>::POINT))
    })?;
    suite
        .run_corpus_matrix_with::<LoadStageReplay<AdmitCandidates, _>, _>(&subject_dir, |kit| {
            fixtures::build_loader(kit.at_point(<AdmitCandidates as LoadTarget>::POINT))
        })?;
    suite.run_corpus_matrix_with::<BindReplay<PublishBindings, _>, _>(&subject_dir, |kit| {
        suites::bind::build_binder(<PublishBindings as BindTarget>::kit(kit))
    })?;
    suite.run_corpus_matrix_with::<BindReplay<ClassifyBindings, _>, _>(&subject_dir, |kit| {
        suites::bind::build_binder(<ClassifyBindings as BindTarget>::kit(kit))
    })?;
    suite.finish()
}

/// Run the growth kernel in a child process and return its Divan table.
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

/// Print both the Divan report and per-element growth lines.
fn growth(samples: u32) -> IoResult<()> {
    let table = divan_report(&std::env::current_exe()?, samples)?;
    let mut output = io::stdout().lock();
    output.write_all(table.as_bytes())?;
    ryo_replay::report::write(SUBJECTS, &table, BASE_RULES, &mut output)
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
            ryo_replay::benches::worker::run(
                SUBJECTS,
                BASE_RULES,
                env!("CARGO_CRATE_NAME"),
                io::stdin().lock(),
            )?;
        }
        [flag, count] if flag == "--growth" || flag == "--sample-count" => {
            growth(count.parse::<u32>().map_err(Error::other)?)?;
        }
        [] => {
            let cases = replay().map_err(Error::other);
            let measurements = growth(3_u32);
            cases.and(measurements)?;
        }
        _ => replay().map_err(Error::other)?,
    }
    Ok(())
}

#[path = "../tests/support/selection/builder.rs"]
mod composition;

#[path = "../tests/support/graph/builder.rs"]
pub(crate) mod graph;

#[path = "../tests/support/prepare/builder.rs"]
pub(crate) mod prepare;
