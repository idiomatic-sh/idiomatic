//! Replay multi-corpus plan lowering and measure each public operation at two input sizes.

#[path = "../tests/support/lower/builder.rs"]
mod builder;
/// Construct replay fixtures and verify the independent oracles.
mod fixtures;
/// Isolated benchmark and replay suites per concept.
mod suites;

use ryo_plan::{ArgumentsService, OperatorsService, ParsersService, TextOpsService};
use std::io::{self, Write as _};
use std::path::Path;
use std::process::{Command, Stdio};
use suites::lower::BASE_INPUTS;

// Unit tests, contracts and replays mirror this wiring so each target selects its recorder.
/// Structured argument parser selected for these fixtures.
type FixtureParsers<I> = ParsersService<ArgumentsService<I>, I>;

/// Operator builders sharing the fixture's recorder.
type FixtureCalls<I> = OperatorsService<
    ArgumentsService<I>,
    FixtureParsers<I>,
    TextOpsService<ArgumentsService<I>, FixtureParsers<I>, I>,
    I,
>;

/// Plan expansion selected for these fixtures.
type FixtureExpansion<I> = ryo_plan::ExpansionService<
    ryo_relations::CatalogService,
    ryo_operators::OperatorCatalogService<instrumentation::Off>,
    ArgumentsService<I>,
    FixtureCalls<I>,
    I,
>;

/// Public plan operations measured in Divan growth benchmarks.
const SUBJECTS: &[&str] = &["lower", "logical", "judge", "passes_mark", "partition_cut"];

/// Register one public operation at `BASE_INPUTS` and `4 * BASE_INPUTS`.
macro_rules! register {
    ($role:ident, $name:ident) => {
        #[divan::bench(args = [BASE_INPUTS, 4_u16 * BASE_INPUTS])]
        fn $name(bencher: divan::Bencher<'_, '_>, size: u16) {
            let measured = suites::$role::$name(bencher, size);
            assert!(
                measured.is_ok(),
                "could not measure {} at {} inputs",
                stringify!($name),
                size
            );
        }
    };
}

register!(lower, lower);
register!(lower, logical);
register!(lower, judge);
register!(passes, passes_mark);
register!(partition, partition_cut);

/// Run all plan replay cases across the standard four-corpus matrix.
fn replay() -> Result<(), ryo_replay::ReplayError> {
    let subject_dir = suites::kind_check::subject_dir();
    let mut suite = ryo_replay::Suite::from_env(io::stdout())?;
    suite
        .run_corpus_matrix::<suites::lower::LowerReplay<ryo_replay::RecordingKit>>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::lower::LogicalReplay<ryo_replay::RecordingKit>>(
        &subject_dir,
    )?;
    suite.run_corpus_matrix::<suites::lower::JudgeReplay<suites::lower::FullJudgment>>(
        &subject_dir,
    )?;
    suite.run_corpus_matrix::<suites::passes::PassesReplay<ryo_replay::RecordingKit>>(
        &subject_dir,
    )?;
    suite.run_corpus_matrix::<suites::partition::PartitionReplay<ryo_replay::RecordingKit>>(
        &subject_dir,
    )?;
    suite.run_corpus_matrix::<suites::expansion::ExpansionReplay<ryo_replay::RecordingKit>>(
        &subject_dir,
    )?;
    suite.run_corpus_matrix::<suites::kind_check::KindCheckReplay<ryo_replay::RecordingKit>>(
        &subject_dir,
    )?;
    suite.run_corpus_matrix::<suites::typing::CheckTypingReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::typing::TypingReplay<ryo_replay::RecordingKit>>(
        &subject_dir,
    )?;
    suite.run_corpus_matrix::<suites::passes::SemijoinsReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::lower::JudgeReplay<suites::lower::ReachableSteps>>(
        &subject_dir,
    )?;
    suite
        .run_corpus_matrix::<suites::lower::JudgeReplay<suites::lower::QueryPack>>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::expansion::ExpandPackReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::partition::PartitionRuleReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::lower::CheckKindsReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::kind_check::UnknownKindReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::partition::ClassifyScopesReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::partition::RuleCutReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::partition::DependencyCutReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::partition::ProjectCrossingReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::partition::KeyedDemandReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::partition::NodeOriginReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::partition::SubjectColumnsReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::partition::FilterReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::partition::SliceReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::partition::TopologicalReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::partition::ConfinedClassReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::partition::EscapedClassReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::lower::BaseProjectionsReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::lower::StepInternerReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::lower::BaseKeysReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::lower::WorkerMergeReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::lower::WidenReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::lower::NormalizeSelectReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::passes::ProbeAnalysisReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::passes::AxisExistsReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::passes::FilterExpressionsReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::expansion::PackOutputsReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::expansion::RuleScopesReplay>(&subject_dir)?;
    // Keep the decoding oracle independent of the lowering workload fingerprints.
    let decode_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/decode");
    suite.run_corpus_matrix::<suites::expansion::DecodingReplay>(decode_dir)?;
    suite.run_corpus_matrix::<suites::expansion::OperatorCallsReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::expansion::CallArgumentsReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::expansion::RelationInputsReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::expansion::SelectConditionsReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::expansion::JoinSelectsReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::expansion::TextCallsReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::expansion::ConstantRowsReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::expansion::FragmentScopesReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::typing::SelectTypesReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::typing::CallTypesReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::typing::ConditionTypesReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::typing::SourceTypesReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::typing::OutputChecksReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::typing::ReshapeTypesReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::typing::BoundsTypesReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::typing::AxisTypesReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::typing::ReplaceTypesReplay>(&subject_dir)?;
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

fn main() -> io::Result<()> {
    let args: Vec<String> = std::env::args()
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
                u32::from(BASE_INPUTS),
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
