//! Replay multi-corpus plan lowering and measure each public operation at two input sizes.
use crate::graph as setup;
use ryo_replay::Capture;
use suites::pattern_plan::PatternPlanReplay;
use suites::statement_typing::StatementTypesReplay;

use divan::Divan;
use ryo_replay::{RecordingKit, ReplayError, Suite};
use std::io;
use std::io::{Error, Result as IoResult, Write as _};
use std::path::Path;
use std::process::{Command, Stdio};
use suites::arguments::CallArgumentsReplay;
use suites::expansion::{
    DecodingReplay, ExpandPackReplay, ExpansionReplay, FragmentScopesReplay, JoinSelectsReplay,
    PackOutputsReplay, RelationInputsReplay, RuleScopesReplay, SelectConditionsReplay,
};
use suites::kind_check::{KindCheckReplay, UnknownKindReplay};
use suites::lower::BASE_INPUTS;
use suites::lower::BaseKeysReplay;
use suites::lower::BaseProjectionsReplay;
use suites::lower::CheckKindsReplay;
use suites::lower::FullJudgment;
use suites::lower::JudgeReplay;
use suites::lower::JudgeTarget;
use suites::lower::LogicalReplay;
use suites::lower::LowerReplay;
use suites::lower::NormalizeSelectReplay;
use suites::lower::QueryPack;
use suites::lower::ReachableSteps;
use suites::lower::StepInternerReplay;
use suites::lower::WidenReplay;
use suites::lower::WorkerMergeReplay;
use suites::operators::OperatorCallsReplay;
use suites::parsers::ConstantRowsReplay;
use suites::partition::{
    ClassifyScopesReplay, ConfinedClassReplay, DependencyCutReplay, EscapedClassReplay,
    FilterReplay, KeyedDemandReplay, NodeOriginReplay, PartitionReplay, PartitionRuleReplay,
    ProjectCrossingReplay, RuleCutReplay, SliceReplay, SubjectColumnsReplay, TopologicalReplay,
};
use suites::passes::{
    AxisExistsReplay, FilterExpressionsReplay, PassesReplay, ProbeAnalysisReplay, SemijoinsReplay,
};
use suites::text_ops::TextCallsReplay;
use suites::typing::{
    AxisTypesReplay, BoundsTypesReplay, CallTypesReplay, CheckTypingReplay, ConditionTypesReplay,
    OutputChecksReplay, ReplaceTypesReplay, ReshapeTypesReplay, SelectTypesReplay,
    SourceTypesReplay, TypingReplay,
};
use suites::typing_sessions::StatementSessionReplay;
#[path = "../tests/support/typing/factory.rs"]
mod graph;
#[path = "../tests/support/operators/factory.rs"]
pub(crate) mod prepare;

#[path = "../tests/support/lower/factory.rs"]
mod factory;
/// Construct replay fixtures and verify the independent oracles.
mod fixtures;
/// Isolated benchmark and replay suites per concept.
mod suites;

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
fn replay() -> Result<(), ReplayError> {
    let subject_dir = suites::kind_check::subject_dir();
    let mut suite = Suite::from_env(io::stdout())?;
    let structural_case = Capture::manifest(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/structural/projection"),
    );
    suite.run::<PatternPlanReplay>(&structural_case)?;
    replay_core_plans(&mut suite, &subject_dir)?;
    replay_partition_and_merge(&mut suite, &subject_dir)?;
    replay_passes_and_typing(&mut suite, &subject_dir)?;
    suite.finish()
}

/// Verify core plans across the captured corpora.
fn replay_core_plans(suite: &mut Suite, subject_dir: &Path) -> Result<(), ReplayError> {
    suite.run_corpus_matrix_with::<LowerReplay<RecordingKit>, _>(subject_dir, fixtures::service)?;
    suite
        .run_corpus_matrix_with::<LogicalReplay<RecordingKit>, _>(subject_dir, fixtures::service)?;
    suite.run_corpus_matrix_with::<JudgeReplay<FullJudgment>, _>(subject_dir, |kit| {
        fixtures::service(<FullJudgment as JudgeTarget>::kit(kit))
    })?;
    suite.run_corpus_matrix_with::<PassesReplay<RecordingKit>, _>(subject_dir, |kit| {
        setup::passes(kit)
    })?;
    suite.run_corpus_matrix_with::<PartitionReplay<RecordingKit>, _>(subject_dir, |kit| {
        setup::partition(kit)
    })?;
    suite.run_corpus_matrix_with::<ExpansionReplay<RecordingKit>, _>(
        subject_dir,
        fixtures::service,
    )?;
    suite.run_corpus_matrix_with::<KindCheckReplay<RecordingKit>, _>(
        subject_dir,
        fixtures::service,
    )?;
    suite.run_corpus_matrix_with::<CheckTypingReplay, _>(
        subject_dir,
        suites::typing::typing_service,
    )?;
    suite
        .run_corpus_matrix_with::<TypingReplay<RecordingKit>, _>(subject_dir, fixtures::service)?;
    suite.run_corpus_matrix_with::<SemijoinsReplay, _>(subject_dir, |kit| {
        setup::passes(kit.at_point("plan.passes.semijoins"))
    })?;
    suite.run_corpus_matrix_with::<JudgeReplay<ReachableSteps>, _>(subject_dir, |kit| {
        fixtures::service(<ReachableSteps as JudgeTarget>::kit(kit))
    })?;
    suite.run_corpus_matrix_with::<JudgeReplay<QueryPack>, _>(subject_dir, |kit| {
        fixtures::service(<QueryPack as JudgeTarget>::kit(kit))
    })?;
    suite.run_corpus_matrix_with::<ExpandPackReplay, _>(subject_dir, fixtures::pack_expansion)?;
    suite.run_corpus_matrix_with::<PartitionRuleReplay, _>(subject_dir, |kit| {
        fixtures::service(kit.at_point("plan.partition"))
    })?;
    suite.run_corpus_matrix_with::<CheckKindsReplay, _>(subject_dir, |kit| {
        fixtures::service(kit.at_point("plan.kind_check"))
    })?;
    suite.run_corpus_matrix_with::<UnknownKindReplay, _>(subject_dir, |kit| {
        fixtures::service(kit.at_point("plan.kind_check"))
    })?;
    suite.run_corpus_matrix_with::<ClassifyScopesReplay, _>(subject_dir, |kit| {
        fixtures::service(
            kit.at_point("ryo_plan::partition::concepts::locality::service::classify_scopes"),
        )
    })?;
    suite.run_corpus_matrix_with::<RuleCutReplay, _>(subject_dir, |kit| {
        fixtures::service(
            kit.at_point("ryo_plan::partition::concepts::crossings::service::compute_rule_cut"),
        )
    })?;
    Ok(())
}

/// Verify partition and merge across the captured corpora.
fn replay_partition_and_merge(suite: &mut Suite, subject_dir: &Path) -> Result<(), ReplayError> {
    suite.run_corpus_matrix_with::<DependencyCutReplay, _>(subject_dir, |kit| {
        fixtures::service(
            kit.at_point("ryo_plan::partition::concepts::crossings::service::compute_rule_cut"),
        )
    })?;
    suite.run_corpus_matrix_with::<ProjectCrossingReplay, _>(subject_dir, |kit| {
        fixtures::service(
            kit.at_point("ryo_plan::partition::concepts::filters::service::project_crossing"),
        )
    })?;
    suite.run_corpus_matrix_with::<KeyedDemandReplay, _>(subject_dir, |kit| {
        fixtures::service(
            kit.at_point("ryo_plan::partition::concepts::demand::service::collect_keyed_domains"),
        )
    })?;
    suite.run_corpus_matrix_with::<NodeOriginReplay, _>(subject_dir, |kit| {
        fixtures::service(
            kit.at_point("ryo_plan::partition::concepts::origin::service::node_origin"),
        )
    })?;
    suite.run_corpus_matrix_with::<SubjectColumnsReplay, _>(subject_dir, |kit| {
        fixtures::service(
            kit.at_point("ryo_plan::partition::concepts::columns::service::compute_subject_scopes"),
        )
    })?;
    suite.run_corpus_matrix_with::<FilterReplay, _>(subject_dir, |kit| {
        fixtures::service(
            kit.at_point("ryo_plan::partition::concepts::pushdown::service::pushdown_cut_filters"),
        )
    })?;
    suite.run_corpus_matrix_with::<SliceReplay, _>(subject_dir, |kit| {
        fixtures::service(
            kit.at_point(
                "ryo_plan::partition::concepts::anchors::service::project_catalog_relations",
            ),
        )
    })?;
    replay_locality(suite, subject_dir)?;
    suite.run_corpus_matrix_with::<BaseProjectionsReplay, _>(subject_dir, |kit| {
        fixtures::service(
            kit.at_point("ryo_plan::lower::concepts::unfold::service::unfold_base_projections"),
        )
    })?;
    suite.run_corpus_matrix_with::<StepInternerReplay, _>(subject_dir, |kit| {
        fixtures::service(
            kit.at_point("ryo_plan::lower::concepts::step_intern::service::intern_steps"),
        )
    })?;
    suite.run_corpus_matrix_with::<BaseKeysReplay, _>(subject_dir, |kit| {
        fixtures::service(
            kit.at_point(
                "ryo_plan::lower::concepts::projection_bases::service::collect_unique_keys",
            ),
        )
    })?;
    suite.run_corpus_matrix_with::<WorkerMergeReplay, _>(subject_dir, |kit| {
        fixtures::service(
            kit.at_point("ryo_plan::lower::concepts::merge::service::build_logical_plan"),
        )
    })?;
    suite.run_corpus_matrix_with::<WidenReplay, _>(subject_dir, |kit| {
        fixtures::service(kit.at_point("ryo_plan::lower::concepts::cse::service::build_widen_plan"))
    })?;
    suite.run_corpus_matrix_with::<NormalizeSelectReplay, _>(subject_dir, |kit| {
        fixtures::service(
            kit.at_point("ryo_plan::lower::concepts::canonical::service::normalize_select"),
        )
    })?;
    Ok(())
}

/// Verify passes and typing across the captured corpora.
fn replay_passes_and_typing(suite: &mut Suite, subject_dir: &Path) -> Result<(), ReplayError> {
    suite.run_corpus_matrix_with::<ProbeAnalysisReplay, _>(subject_dir, |kit| {
        setup::passes(
            kit.at_point("ryo_plan::passes::concepts::reachability::service::find_probes"),
        )
    })?;
    suite.run_corpus_matrix_with::<AxisExistsReplay, _>(subject_dir, |kit| {
        setup::passes(kit.at_point("ryo_plan::passes::concepts::axis_marks::service::mark_axes"))
    })?;
    suite.run_corpus_matrix_with::<FilterExpressionsReplay, _>(subject_dir, |kit| {
        setup::passes(
            kit.at_point("ryo_plan::passes::concepts::expressions::service::mark_pushdowns"),
        )
    })?;
    replay_expansion_components(suite, subject_dir)?;
    suite.run_corpus_matrix_with::<StatementSessionReplay, _>(subject_dir, |kit| {
        suites::typing_sessions::observed_checker(&kit)
    })?;
    suite.run_corpus_matrix_with::<SelectTypesReplay, _>(subject_dir, |kit| {
        suites::typing::typing_service(
            kit.at_point("ryo_plan::typing::concepts::select::service::type_select"),
        )
    })?;
    suite.run_corpus_matrix_with::<StatementTypesReplay, _>(subject_dir, |kit| {
        suites::typing::typing_service(
            kit.at_point("ryo_plan::typing::concepts::statement_typing::service::run_typing"),
        )
    })?;
    suite.run_corpus_matrix_with::<CallTypesReplay, _>(subject_dir, |kit| {
        suites::typing::typing_service(
            kit.at_point("ryo_plan::typing::concepts::calls::service::type_call"),
        )
    })?;
    suite.run_corpus_matrix_with::<ConditionTypesReplay, _>(subject_dir, |kit| {
        suites::typing::typing_service(
            kit.at_point("ryo_plan::typing::concepts::conditions::service::check_conditions"),
        )
    })?;
    suite.run_corpus_matrix_with::<SourceTypesReplay, _>(subject_dir, |kit| {
        suites::typing::typing_service(
            kit.at_point("ryo_plan::typing::concepts::resolve::service::resolve_source"),
        )
    })?;
    suite.run_corpus_matrix_with::<OutputChecksReplay, _>(subject_dir, |kit| {
        suites::typing::typing_service(
            kit.at_point("ryo_plan::typing::concepts::checks::service::output_headings"),
        )
    })?;
    suite.run_corpus_matrix_with::<ReshapeTypesReplay, _>(subject_dir, |kit| {
        suites::typing::typing_service(
            kit.at_point("ryo_plan::typing::concepts::reshape::service::type_reshape"),
        )
    })?;
    suite.run_corpus_matrix_with::<BoundsTypesReplay, _>(subject_dir, |kit| {
        suites::typing::typing_service(
            kit.at_point("ryo_plan::typing::concepts::grouping::service::type_span_bounds"),
        )
    })?;
    suite.run_corpus_matrix_with::<AxisTypesReplay, _>(subject_dir, |kit| {
        suites::typing::typing_service(
            kit.at_point("ryo_plan::typing::concepts::graph::service::type_axis"),
        )
    })?;
    suite.run_corpus_matrix_with::<ReplaceTypesReplay, _>(subject_dir, |kit| {
        suites::typing::typing_service(
            kit.at_point("ryo_plan::typing::concepts::patterns::service::type_replace"),
        )
    })?;
    Ok(())
}

/// Run the Divan growth kernel in a child process and return its formatted table.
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

/// Print both the Divan table and its normalized per-input growth report.
fn growth(samples: u32) -> IoResult<()> {
    let table = divan_report(&std::env::current_exe()?, samples)?;
    let mut output = io::stdout().lock();
    output.write_all(table.as_bytes())?;
    ryo_replay::report::write(SUBJECTS, &table, u32::from(BASE_INPUTS), &mut output)
}

fn main() -> IoResult<()> {
    let args: Vec<String> = ryo_replay::bench_args(std::env::args().skip(1)).collect();
    match args.as_slice() {
        [flag, count] if flag == "--divan-samples" => {
            Divan::default()
                .sample_count(count.parse::<u32>().map_err(Error::other)?)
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

/// Measure topological classification and both class confinement outcomes.
fn replay_locality(suite: &mut Suite, subject_dir: &Path) -> Result<(), ReplayError> {
    suite.run_corpus_matrix_with::<TopologicalReplay, _>(subject_dir, |kit| {
        setup::partition(kit.at_point("ryo_plan::partition::concepts::classify::service::classify"))
    })?;
    suite.run_corpus_matrix_with::<ConfinedClassReplay, _>(subject_dir, |kit| {
        setup::partition(
            kit.at_point("ryo_plan::partition::concepts::subtree::service::is_local_class"),
        )
    })?;
    suite.run_corpus_matrix_with::<EscapedClassReplay, _>(subject_dir, |kit| {
        setup::partition(
            kit.at_point("ryo_plan::partition::concepts::subtree::service::is_local_class"),
        )
    })?;
    Ok(())
}

/// Replay decoding, input resolution and rule expansion under their captured clocks.
fn replay_expansion_components(suite: &mut Suite, subject_dir: &Path) -> Result<(), ReplayError> {
    suite.run_corpus_matrix_with::<PackOutputsReplay, _>(subject_dir, |kit| {
        fixtures::pack_expansion(
            kit.at_point("ryo_plan::expansion::concepts::pack::service::finish_written_program"),
        )
    })?;
    suite.run_corpus_matrix_with::<RuleScopesReplay, _>(subject_dir, |kit| {
        fixtures::pack_expansion(
            kit.at_point("ryo_plan::expansion::concepts::state::service::prepare_rule_scope"),
        )
    })?;
    // Keep the decoding oracle independent of the lowering workload fingerprints.
    let decode_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/decode");
    suite.run_corpus_matrix_with::<DecodingReplay, _>(decode_dir, fixtures::decoders)?;
    suite.run_corpus_matrix_with::<OperatorCallsReplay, _>(subject_dir, |kit| {
        fixtures::pack_expansion(
            kit.at_point("ryo_plan::expansion::concepts::operators::service::build_operator_call"),
        )
    })?;
    suite.run_corpus_matrix_with::<CallArgumentsReplay, _>(subject_dir, |kit| {
        fixtures::pack_expansion(
            kit.at_point("ryo_plan::expansion::concepts::arguments::service::deduplicate_args"),
        )
    })?;
    suite.run_corpus_matrix_with::<RelationInputsReplay, _>(subject_dir, |kit| {
        fixtures::pack_expansion(
            kit.at_point("ryo_plan::expansion::concepts::relations::service::resolve_relation"),
        )
    })?;
    suite.run_corpus_matrix_with::<SelectConditionsReplay, _>(subject_dir, |kit| {
        fixtures::pack_expansion(
            kit.at_point("ryo_plan::expansion::concepts::filters::service::lower_select_condition"),
        )
    })?;
    suite.run_corpus_matrix_with::<JoinSelectsReplay, _>(subject_dir, |kit| {
        fixtures::pack_expansion(
            kit.at_point("ryo_plan::expansion::concepts::join::service::lower_join_select"),
        )
    })?;
    suite.run_corpus_matrix_with::<TextCallsReplay, _>(subject_dir, |kit| {
        fixtures::pack_expansion(
            kit.at_point(
                "ryo_plan::expansion::concepts::text_ops::service::build_text_and_tree_call",
            ),
        )
    })?;
    suite.run_corpus_matrix_with::<ConstantRowsReplay, _>(subject_dir, |kit| {
        fixtures::pack_expansion(
            kit.at_point("ryo_plan::expansion::concepts::parsers::service::take_constant_rows"),
        )
    })?;
    suite.run_corpus_matrix_with::<FragmentScopesReplay, _>(subject_dir, |kit| {
        fixtures::pack_expansion(
            kit.at_point(
                "ryo_plan::expansion::concepts::statements::service::build_fragment_scope",
            ),
        )
    })?;
    Ok(())
}
