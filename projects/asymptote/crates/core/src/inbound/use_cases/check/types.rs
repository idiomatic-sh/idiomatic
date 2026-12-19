//! The types of the `check` use case: plain data, public fields and derives, with no constructor and no inherent impl.

use std::sync::Arc;

use crate::application::accepted_state::service::AcceptedState;
use crate::application::accepted_state::types::LockChanges;
use crate::domain::ratchet::types::Writing;
use crate::outbound::bmf::interface::BmfPort;
use crate::outbound::check_store::interface::CheckStorePort;
use crate::outbound::digest::interface::DigestPort;
use crate::outbound::digest::types::LineFingerprints;
use crate::outbound::junit::interface::JunitPort;
use crate::outbound::lock::interface::LockPort;
use crate::outbound::manifest::interface::ManifestPort;
use crate::outbound::repository::interface::RepositoryPort;
use crate::outbound::repository::types::MatchedTargets;
use crate::outbound::sarif::interface::SarifPort;
use crate::outbound::sources::interface::SourcesPort;
use crate::outbound::tools::interface::ToolsPort;
use asymptote_values::domain::judgement::types::{Judgement, Run, Verdict};
use asymptote_values::domain::manifest::types::{Groups, Jobs, ProductRoot, Tool};
use asymptote_values::domain::operations::types::Revision;
use asymptote_values::domain::perf::types::PerfOutcome;
use asymptote_values::domain::violations::types::{RepoPath, ToolId};

/// What the run is judged against.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Against {
    /// The lock in the working tree.
    Lock,
    /// The caller's literal file paths, made absolute at the CLI edge.
    Files(Vec<std::path::PathBuf>),
    /// All net on-disk changes relative to HEAD.
    WorkingTree,
    /// The working-tree lock, selecting targeted tools against the staged Git index.
    Staged,
    /// The working-tree lock, selecting tools whose target changed from the merge base with `<rev>` to `HEAD` or
    /// whose lock records changed from the merge base to the working tree, plus untargeted tools.
    Since(Revision),
}

/// Whether each tool's fix command runs first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fixing {
    /// It does, before the tools run.
    Fix,
    /// It does not.
    Report,
}

/// Whether `check` executes tools or only plans tool selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckMode {
    /// Execute selected tools and judge their output.
    Run,
    /// Resolve tool selection without executing any tools or writing any locks.
    Plan,
}

/// How many tools a check runs concurrently.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Concurrency {
    /// Use the manifest's `jobs` setting (or 1 when omitted).
    #[default]
    Manifest,
    /// Override the manifest with up to this many concurrent tools.
    Override(Jobs),
}

/// What `check` is asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckRequest {
    /// Where to look for the product: this directory, then its ancestors.
    pub start: ProductRoot,
    /// What it is judged against.
    pub against: Against,
    /// Whether each tool's fix runs first.
    pub fixing: Fixing,
    /// The groups whose tools run; the lock's records of any other tool are not judged.
    pub groups: Groups,
    /// Specific tool ids to run; empty selects every tool in `groups`.
    pub tools: Vec<ToolId>,
    /// Whether perf improvements may write the lock; `DryRun` withholds lock writes.
    pub writing: Writing,
    /// Whether to execute selected tools or only plan selection.
    pub mode: CheckMode,
    /// Concurrency limit for running selected tools.
    pub jobs: Concurrency,
}

/// Why a tool is selected to run in a check plan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunReason {
    /// The tool declares no target glob and runs on full checks and revision diffs.
    Untargeted,
    /// Full check with no path filter runs every selected tool.
    FullCheck,
    /// A changed or supplied file matched the tool's target glob.
    MatchedPath(RepoPath),
    /// The tool's lock records changed across the diff.
    LockChanged,
}

/// Why a tool is skipped in a check plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkipReason {
    /// The tool's groups do not intersect the requested `--groups` / `--hook`.
    OutsideGroups,
    /// The tool's id is not among the requested `--tool` ids.
    OutsideTools,
    /// The tool is excluded by both `--groups` / `--hook` and `--tool`.
    OutsideGroupsAndTools,
    /// No changed or supplied file matched the tool's target glob.
    NoMatchedFiles,
    /// The tool declares no target glob and is skipped on changed-path checks unless its lock changed.
    Untargeted,
}

/// Whether a tool will run or be skipped, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlanDecision {
    /// The tool will run.
    Run(RunReason),
    /// The tool will be skipped.
    Skip(SkipReason),
}

/// One configured tool's planned action, in manifest order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlannedTool {
    /// The tool id.
    pub tool: ToolId,
    /// Whether it runs or is skipped, and why.
    pub decision: PlanDecision,
}

/// Whether a tool ran, or its last run was reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reuse {
    /// Its inputs did not move since its last completed run, which is reused.
    Reused,
    /// It ran.
    Ran,
}

/// One tool's run in this check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolRun {
    /// Complete failure streams, when this run retained them.
    pub failure_output: asymptote_values::domain::reports::types::FailureOutput,
    /// The run.
    pub run: Run,
    /// Whether it ran now.
    pub reuse: Reuse,
}

/// The matched target globs and lock delta resolved once for both `CheckMode::Plan` and `CheckMode::Run`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct TargetSelection {
    /// Target globs that matched changed files, mapped to the first matched file path.
    pub(super) matched: MatchedTargets,
    /// Tools whose lock records changed across the active diff.
    pub(super) lock_changed: LockChanges,
}

/// The configured tools split into those this check runs and those whose records it excludes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SelectedTools {
    /// Tools selected to run.
    pub tools: Vec<Tool>,
    /// Tool ids skipped by group or target.
    pub excluded: Vec<ToolId>,
}

/// A file a check read: its lines' fingerprints.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadFile {
    /// Each line's fingerprint.
    pub lines: LineFingerprints,
}

/// What `check` answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckReport {
    /// The product.
    pub root: ProductRoot,
    /// Each tool's run, in the order they are configured.
    pub runs: Vec<ToolRun>,
    /// What the runs mean against the baseline.
    pub outcome: Judgement,
    /// What they come to.
    pub verdict: Verdict,
    /// What they were judged against.
    pub against: Against,
    /// What the tools' measurements mean against the lock's perf records.
    pub perf: PerfOutcome,
    /// The fix commands that did not succeed, in the order they ran; the check ran on over what they left.
    pub failed_fixes: Vec<FailedFix>,
    /// Planned tool decisions in manifest order, populated when `CheckMode::Plan` is requested.
    pub planned: Vec<PlannedTool>,
}

/// A fix command that did not succeed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FailedFix {
    /// The tool whose fix it was.
    pub tool: ToolId,
    /// How it failed.
    pub failure: asymptote_values::domain::judgement::types::Failure,
}

/// The ports `check` reaches the outside through.
#[derive(Debug)]
pub struct CheckPorts {
    /// The product's `asymptote.toml`.
    pub manifest: Arc<dyn ManifestPort>,
    /// Accepted records and their history, bound to the product's ports.
    pub accepted: AcceptedState,
    /// The tools' processes.
    pub tools: Arc<dyn ToolsPort>,
    /// The tools' SARIF, and the log printed.
    pub sarif: Arc<dyn SarifPort>,
    /// The tools' Bencher Metric Format.
    pub bmf: Arc<dyn BmfPort>,
    /// The tools' `JUnit` reports.
    pub junit: Arc<dyn JunitPort>,
    /// The lock, which an improved perf record is written to.
    pub lock: Arc<dyn LockPort>,
    /// The files tools report on.
    pub sources: Arc<dyn SourcesPort>,
    /// Fingerprints and digests.
    pub digest: Arc<dyn DigestPort>,
    /// The kept report and fold.
    pub store: Arc<dyn CheckStorePort>,
    /// Git.
    pub repository: Arc<dyn RepositoryPort>,
}
