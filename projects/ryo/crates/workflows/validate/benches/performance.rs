//! Replay multi-corpus query validation and measure `validate` growth at two input sizes.

#![expect(
    clippy::inline_modules,
    reason = "hex-replays places bench case modules directly under benches/inbound/use_cases and benches/outbound"
)]

mod inbound {
    //! Inbound use-case replay modules.
    pub(crate) mod use_cases {
        //! Colocated use-case replay modules.
        pub(crate) mod validate;
    }
}

mod outbound {
    //! Outbound port adapter replay modules.
    pub(crate) mod check;
    pub(crate) mod judge;
}

use inbound::use_cases::validate::{
    BASE_INPUTS, SingleValidationReplay, ValidateReplay, subject_dir, validate_growth,
};
use outbound::check::{CheckReplay, DeclarationReplay};
use outbound::judge::JudgeReplay;
use std::io::{self, Write as _};
use std::path::Path;
use std::process::{Command, Stdio};

use instrumentation::Off;
use ryo_ryoql::{SyntaxEnv, SyntaxService};
/// Zero-cost syntax environment for the inner checker.
pub(crate) struct BenchSyntaxEnv;

impl SyntaxEnv for BenchSyntaxEnv {
    type Documents = ryo_ryoql::ProgramTextService<
        ryo_ryoql::ProgramLineService<
            ryo_ryoql::QuerySyntaxService<
                ryo_ryoql::QueryTokensService<Self::Instruments>,
                Self::Instruments,
            >,
            ryo_ryoql::QueryTokensService<Self::Instruments>,
            Self::Instruments,
        >,
        ryo_ryoql::ProgramIdentityService<Self::Instruments>,
        Self::Instruments,
    >;
    type Instruments = Off;
}

/// Compose the production document parser selected for these benchmarks.
const fn syntax_reader() -> SyntaxService<BenchSyntaxEnv> {
    SyntaxService::new(
        ryo_ryoql::ProgramTextService::new(
            ryo_ryoql::ProgramLineService::new(
                ryo_ryoql::QuerySyntaxService::new(ryo_ryoql::QueryTokensService::new(Off), Off),
                ryo_ryoql::QueryTokensService::new(Off),
                Off,
            ),
            ryo_ryoql::ProgramIdentityService::new(Off),
            Off,
        ),
        Off,
    )
}

/// Public operations measured in Divan growth benchmarks.
const SUBJECTS: &[&str] = &["validate"];

/// Measure `ValidateUseCase::validate` at `BASE_INPUTS` and `4 * BASE_INPUTS`.
#[divan::bench(args = [BASE_INPUTS, 4_u16 * BASE_INPUTS])]
fn validate(bencher: divan::Bencher<'_, '_>, size: u16) {
    let measured = validate_growth(bencher, size);
    assert!(
        measured.is_ok(),
        "could not measure validate at {size} inputs"
    );
}

/// Run all validate replay cases across the standard four-corpus matrix.
fn replay() -> Result<(), ryo_replay::ReplayError> {
    let dir = subject_dir();
    let mut suite = ryo_replay::Suite::from_env(io::stdout())?;
    suite.run_corpus_matrix::<DeclarationReplay>(&dir)?;
    suite.run_corpus_matrix::<SingleValidationReplay>(&dir)?;
    suite.run_corpus_matrix::<ValidateReplay<ryo_replay::RecordingKit>>(&dir)?;
    suite.run_corpus_matrix::<CheckReplay<ryo_replay::RecordingKit>>(&dir)?;
    suite.run_corpus_matrix::<CheckReplay<ryo_replay::RecordingKit, true>>(&dir)?;
    suite.run_corpus_matrix::<JudgeReplay<ryo_replay::RecordingKit>>(&dir)?;
    suite.run_corpus_matrix::<JudgeReplay<ryo_replay::RecordingKit, true>>(&dir)?;
    suite.finish()
}

/// Run the Divan growth kernel in a child process and return its formatted table.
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

/// Print both the Divan table and its normalized per-input growth report.
fn growth(samples: u32) -> io::Result<()> {
    let table = divan_report(&std::env::current_exe()?, samples)?;
    let mut output = io::stdout().lock();
    output.write_all(table.as_bytes())?;
    ryo_replay::report::write(SUBJECTS, &table, u32::from(BASE_INPUTS), &mut output)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args()
        .skip(1)
        .filter(|arg| arg != "--bench")
        .collect();
    match args.as_slice() {
        [flag, count] if flag == "--divan-samples" => {
            divan::Divan::default()
                .sample_count(count.parse()?)
                .run_benches();
        }
        [flag] if flag == "--stock-worker" => {
            ryo_replay::benches::worker::run(
                SUBJECTS,
                u32::from(BASE_INPUTS),
                env!("CARGO_CRATE_NAME"),
                io::stdin().lock(),
            )?;
        }
        [flag, count] if flag == "--growth" || flag == "--sample-count" => {
            growth(count.parse()?)?;
        }
        [] => {
            let cases = replay().map_err(io::Error::other);
            let measurements = growth(3_u32);
            cases.and(measurements)?;
        }
        _ => replay()?,
    }
    Ok(())
}
