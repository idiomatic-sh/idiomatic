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

use inbound::use_cases::validate::{SingleValidationReplay, ValidateReplay, validate_growth};
use outbound::check::{CheckReplay, DeclarationReplay};
use outbound::judge::JudgeReplay;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use instrumentation::Off;
use ryo_operators::{CompareService, OperatorCatalogService};
use ryo_plan::{
    ArgumentsService, LowerEnv, LowerParts, LowerService, OperatorsService, ParsersService,
    PartitionService, PassesService, TextOpsService,
};
use ryo_relations::{CatalogService, DescriptionService, TermsService};

/// Zero-cost lowering environment for inner `LowerService`.
struct BenchLowerEnv;

impl LowerEnv for BenchLowerEnv {
    type Catalog = CatalogService;
    type Operators = OperatorCatalogService<Off>;
    type Expand = ryo_plan::ExpansionService<
        Self::Catalog,
        Self::Operators,
        ArgumentsService<Off>,
        OperatorsService<
            ArgumentsService<Off>,
            ParsersService<ArgumentsService<Off>, Off>,
            TextOpsService<ArgumentsService<Off>, ParsersService<ArgumentsService<Off>, Off>, Off>,
            Off,
        >,
        Off,
    >;
    type KindCheck = ryo_plan::KindCheckService<CatalogService, CompareService<Off>, Off>;
    type Typing = ryo_plan::TypingService<CatalogService, DescriptionService, TermsService, Off>;
    type Passes = PassesService<Off>;
    type Partition = PartitionService<Off>;
    type Instruments = Off;
}

/// Build an uninstrumented production [`LowerService`].
fn lower_service() -> LowerService<BenchLowerEnv> {
    let operators = OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off);
    LowerService::new(LowerParts {
        catalog: CatalogService,
        operators: operators.clone(),
        expand: {
            let arguments = ArgumentsService::new(Off);
            let parsers = ParsersService::new(arguments.clone(), Off);
            let text = TextOpsService::new(arguments.clone(), parsers.clone(), Off);
            let calls = OperatorsService::new(arguments.clone(), parsers, text, Off);
            ryo_plan::ExpansionService::new(CatalogService, operators, arguments, calls, Off)
        },
        kind_check: ryo_plan::KindCheckService::new(
            CatalogService,
            CompareService::new(ryo_operators::FunctionItems::all(), Off),
            Off,
        ),
        typing: ryo_plan::TypingService::new(CatalogService, DescriptionService, TermsService, Off),
        passes: PassesService::new(Off),
        partition: PartitionService::new(Off),
        instruments: Off,
    })
}

/// Base iteration count for paired Divan growth benchmarks; large size is `4 * BASE_INPUTS`.
const BASE_INPUTS: u16 = 4;

/// Locate the multi-corpus replay subject directory.
fn subject_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/validate")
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
