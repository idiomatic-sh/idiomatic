//! Replay multi-corpus plan lowering and measure each public operation at two input sizes.

#[path = "../tests/support/lower/builder.rs"]
mod builder;
/// Construct replay fixtures and verify the independent oracles.
mod fixtures;
/// Isolated benchmark and replay suites per concept.
mod suites;

use std::io::{self, Write as _};
use std::path::Path;
use std::process::{Command, Stdio};
use suites::lower::BASE_INPUTS;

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
    replay_core_plans(&mut suite, &subject_dir)?;
    replay_partition_and_merge(&mut suite, &subject_dir)?;
    replay_passes_and_typing(&mut suite, &subject_dir)?;
    suite.finish()
}

/// Verify core plans across the captured corpora.
fn replay_core_plans(
    suite: &mut ryo_replay::Suite,
    subject_dir: &Path,
) -> Result<(), ryo_replay::ReplayError> {
    suite.run_corpus_matrix_with::<suites::lower::LowerReplay<ryo_replay::RecordingKit>, _>(
        subject_dir,
        fixtures::service,
    )?;
    suite.run_corpus_matrix_with::<suites::lower::LogicalReplay<ryo_replay::RecordingKit>, _>(
        subject_dir,
        fixtures::service,
    )?;
    suite.run_corpus_matrix_with::<suites::lower::JudgeReplay<suites::lower::FullJudgment>, _>(
        subject_dir,
        |kit| {
            fixtures::service(<suites::lower::FullJudgment as suites::lower::JudgeTarget>::kit(kit))
        },
    )?;
    suite
        .run_corpus_matrix::<suites::passes::PassesReplay<ryo_replay::RecordingKit>>(subject_dir)?;
    suite
        .run_corpus_matrix_with::<suites::partition::PartitionReplay<ryo_replay::RecordingKit>, _>(
            subject_dir,
            |kit| ryo_plan::factory::new(kit).partition(),
        )?;
    suite
        .run_corpus_matrix_with::<suites::expansion::ExpansionReplay<ryo_replay::RecordingKit>, _>(
            subject_dir,
            fixtures::service,
        )?;
    suite
        .run_corpus_matrix_with::<suites::kind_check::KindCheckReplay<ryo_replay::RecordingKit>, _>(
            subject_dir,
            fixtures::service,
        )?;
    suite.run_corpus_matrix_with::<suites::typing::CheckTypingReplay, _>(
        subject_dir,
        suites::typing::typing_service,
    )?;
    suite.run_corpus_matrix_with::<suites::typing::TypingReplay<ryo_replay::RecordingKit>, _>(
        subject_dir,
        fixtures::service,
    )?;
    suite.run_corpus_matrix::<suites::passes::SemijoinsReplay>(subject_dir)?;
    suite.run_corpus_matrix_with::<suites::lower::JudgeReplay<suites::lower::ReachableSteps>, _>(
        subject_dir,
        |kit| {
            fixtures::service(
                <suites::lower::ReachableSteps as suites::lower::JudgeTarget>::kit(kit),
            )
        },
    )?;
    suite.run_corpus_matrix_with::<suites::lower::JudgeReplay<suites::lower::QueryPack>, _>(
        subject_dir,
        |kit| fixtures::service(<suites::lower::QueryPack as suites::lower::JudgeTarget>::kit(kit)),
    )?;
    suite.run_corpus_matrix::<suites::expansion::ExpandPackReplay>(subject_dir)?;
    suite.run_corpus_matrix_with::<suites::partition::PartitionRuleReplay, _>(
        subject_dir,
        |kit| fixtures::service(kit.at_point("plan.partition")),
    )?;
    suite.run_corpus_matrix_with::<suites::lower::CheckKindsReplay, _>(subject_dir, |kit| {
        fixtures::service(kit.at_point("plan.kind_check"))
    })?;
    suite
        .run_corpus_matrix_with::<suites::kind_check::UnknownKindReplay, _>(subject_dir, |kit| {
            fixtures::service(kit.at_point("plan.kind_check"))
        })?;
    suite.run_corpus_matrix_with::<suites::partition::ClassifyScopesReplay, _>(
        subject_dir,
        |kit| {
            fixtures::service(
                kit.at_point("ryo_plan::partition::concepts::locality::service::classify_scopes"),
            )
        },
    )?;
    suite.run_corpus_matrix_with::<suites::partition::RuleCutReplay, _>(subject_dir, |kit| {
        fixtures::service(
            kit.at_point("ryo_plan::partition::concepts::crossings::service::compute_rule_cut"),
        )
    })?;
    Ok(())
}

/// Verify partition and merge across the captured corpora.
fn replay_partition_and_merge(
    suite: &mut ryo_replay::Suite,
    subject_dir: &Path,
) -> Result<(), ryo_replay::ReplayError> {
    suite.run_corpus_matrix_with::<suites::partition::DependencyCutReplay, _>(
        subject_dir,
        |kit| {
            fixtures::service(
                kit.at_point("ryo_plan::partition::concepts::crossings::service::compute_rule_cut"),
            )
        },
    )?;
    suite.run_corpus_matrix_with::<suites::partition::ProjectCrossingReplay, _>(
        subject_dir,
        |kit| {
            fixtures::service(
                kit.at_point("ryo_plan::partition::concepts::filters::service::project_crossing"),
            )
        },
    )?;
    suite.run_corpus_matrix_with::<suites::partition::KeyedDemandReplay, _>(
        subject_dir,
        |kit| {
            fixtures::service(
                kit.at_point(
                    "ryo_plan::partition::concepts::demand::service::collect_keyed_domains",
                ),
            )
        },
    )?;
    suite.run_corpus_matrix_with::<suites::partition::NodeOriginReplay, _>(subject_dir, |kit| {
        fixtures::service(
            kit.at_point("ryo_plan::partition::concepts::origin::service::node_origin"),
        )
    })?;
    suite.run_corpus_matrix_with::<suites::partition::SubjectColumnsReplay, _>(
        subject_dir,
        |kit| {
            fixtures::service(kit.at_point(
                "ryo_plan::partition::concepts::columns::service::compute_subject_scopes",
            ))
        },
    )?;
    suite.run_corpus_matrix_with::<suites::partition::FilterReplay, _>(subject_dir, |kit| {
        fixtures::service(
            kit.at_point("ryo_plan::partition::concepts::pushdown::service::pushdown_cut_filters"),
        )
    })?;
    suite.run_corpus_matrix_with::<suites::partition::SliceReplay, _>(subject_dir, |kit| {
        fixtures::service(
            kit.at_point(
                "ryo_plan::partition::concepts::anchors::service::project_catalog_relations",
            ),
        )
    })?;
    replay_locality(suite, subject_dir)?;
    suite.run_corpus_matrix_with::<suites::lower::BaseProjectionsReplay, _>(
        subject_dir,
        |kit| {
            fixtures::service(
                kit.at_point("ryo_plan::lower::concepts::unfold::service::unfold_base_projections"),
            )
        },
    )?;
    suite.run_corpus_matrix_with::<suites::lower::StepInternerReplay, _>(subject_dir, |kit| {
        fixtures::service(kit.at_point("ryo_plan::lower::concepts::intern::service::intern_steps"))
    })?;
    suite.run_corpus_matrix_with::<suites::lower::BaseKeysReplay, _>(subject_dir, |kit| {
        fixtures::service(
            kit.at_point("ryo_plan::lower::concepts::bases::service::collect_unique_keys"),
        )
    })?;
    suite.run_corpus_matrix_with::<suites::lower::WorkerMergeReplay, _>(subject_dir, |kit| {
        fixtures::service(
            kit.at_point("ryo_plan::lower::concepts::merge::service::build_logical_plan"),
        )
    })?;
    suite.run_corpus_matrix_with::<suites::lower::WidenReplay, _>(subject_dir, |kit| {
        fixtures::service(kit.at_point("ryo_plan::lower::concepts::cse::service::build_widen_plan"))
    })?;
    suite.run_corpus_matrix_with::<suites::lower::NormalizeSelectReplay, _>(
        subject_dir,
        |kit| {
            fixtures::service(
                kit.at_point("ryo_plan::lower::concepts::canonical::service::normalize_select"),
            )
        },
    )?;
    Ok(())
}

/// Verify passes and typing across the captured corpora.
fn replay_passes_and_typing(
    suite: &mut ryo_replay::Suite,
    subject_dir: &Path,
) -> Result<(), ryo_replay::ReplayError> {
    suite.run_corpus_matrix::<suites::passes::ProbeAnalysisReplay>(subject_dir)?;
    suite.run_corpus_matrix::<suites::passes::AxisExistsReplay>(subject_dir)?;
    suite.run_corpus_matrix::<suites::passes::FilterExpressionsReplay>(subject_dir)?;
    suite.run_corpus_matrix::<suites::expansion::PackOutputsReplay>(subject_dir)?;
    suite.run_corpus_matrix::<suites::expansion::RuleScopesReplay>(subject_dir)?;
    // Keep the decoding oracle independent of the lowering workload fingerprints.
    let decode_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/decode");
    suite.run_corpus_matrix::<suites::expansion::DecodingReplay>(decode_dir)?;
    suite.run_corpus_matrix::<suites::expansion::OperatorCallsReplay>(subject_dir)?;
    suite.run_corpus_matrix::<suites::expansion::CallArgumentsReplay>(subject_dir)?;
    suite.run_corpus_matrix::<suites::expansion::RelationInputsReplay>(subject_dir)?;
    suite.run_corpus_matrix::<suites::expansion::SelectConditionsReplay>(subject_dir)?;
    suite.run_corpus_matrix::<suites::expansion::JoinSelectsReplay>(subject_dir)?;
    suite.run_corpus_matrix::<suites::expansion::TextCallsReplay>(subject_dir)?;
    suite.run_corpus_matrix::<suites::expansion::ConstantRowsReplay>(subject_dir)?;
    suite.run_corpus_matrix::<suites::expansion::FragmentScopesReplay>(subject_dir)?;
    suite.run_corpus_matrix_with::<suites::typing_sessions::StatementSessionReplay, _>(
        subject_dir,
        |kit| suites::typing_sessions::observed_checker(&kit),
    )?;
    suite.run_corpus_matrix_with::<suites::typing::SelectTypesReplay, _>(subject_dir, |kit| {
        suites::typing::typing_service(
            kit.at_point("ryo_plan::typing::concepts::select::service::type_select"),
        )
    })?;
    suite.run_corpus_matrix_with::<suites::typing::StatementTypesReplay, _>(
        subject_dir,
        |kit| {
            suites::typing::typing_service(
                kit.at_point("ryo_plan::typing::concepts::statement_typing::service::run_typing"),
            )
        },
    )?;
    suite.run_corpus_matrix_with::<suites::typing::CallTypesReplay, _>(subject_dir, |kit| {
        suites::typing::typing_service(
            kit.at_point("ryo_plan::typing::concepts::calls::service::type_call"),
        )
    })?;
    suite.run_corpus_matrix_with::<suites::typing::ConditionTypesReplay, _>(
        subject_dir,
        |kit| {
            suites::typing::typing_service(
                kit.at_point("ryo_plan::typing::concepts::conditions::service::check_conditions"),
            )
        },
    )?;
    suite.run_corpus_matrix_with::<suites::typing::SourceTypesReplay, _>(subject_dir, |kit| {
        suites::typing::typing_service(
            kit.at_point("ryo_plan::typing::concepts::resolve::service::resolve_source"),
        )
    })?;
    suite.run_corpus_matrix_with::<suites::typing::OutputChecksReplay, _>(subject_dir, |kit| {
        suites::typing::typing_service(
            kit.at_point("ryo_plan::typing::concepts::checks::service::output_headings"),
        )
    })?;
    suite.run_corpus_matrix_with::<suites::typing::ReshapeTypesReplay, _>(subject_dir, |kit| {
        suites::typing::typing_service(
            kit.at_point("ryo_plan::typing::concepts::reshape::service::type_reshape"),
        )
    })?;
    suite.run_corpus_matrix_with::<suites::typing::BoundsTypesReplay, _>(subject_dir, |kit| {
        suites::typing::typing_service(
            kit.at_point("ryo_plan::typing::concepts::grouping::service::type_span_bounds"),
        )
    })?;
    suite.run_corpus_matrix_with::<suites::typing::AxisTypesReplay, _>(subject_dir, |kit| {
        suites::typing::typing_service(
            kit.at_point("ryo_plan::typing::concepts::graph::service::type_axis"),
        )
    })?;
    suite.run_corpus_matrix_with::<suites::typing::ReplaceTypesReplay, _>(subject_dir, |kit| {
        suites::typing::typing_service(
            kit.at_point("ryo_plan::typing::concepts::patterns::service::type_replace"),
        )
    })?;
    Ok(())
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

/// Measure topological classification and both class confinement outcomes.
fn replay_locality(
    suite: &mut ryo_replay::Suite,
    subject_dir: &Path,
) -> Result<(), ryo_replay::ReplayError> {
    suite.run_corpus_matrix_with::<suites::partition::TopologicalReplay, _>(
        subject_dir,
        |kit| {
            ryo_plan::factory::new(
                kit.at_point("ryo_plan::partition::concepts::classify::service::classify"),
            )
            .partition()
        },
    )?;
    suite.run_corpus_matrix_with::<suites::partition::ConfinedClassReplay, _>(
        subject_dir,
        |kit| {
            ryo_plan::factory::new(
                kit.at_point("ryo_plan::partition::concepts::subtree::service::is_local_class"),
            )
            .partition()
        },
    )?;
    suite.run_corpus_matrix_with::<suites::partition::EscapedClassReplay, _>(
        subject_dir,
        |kit| {
            ryo_plan::factory::new(
                kit.at_point("ryo_plan::partition::concepts::subtree::service::is_local_class"),
            )
            .partition()
        },
    )?;
    Ok(())
}
