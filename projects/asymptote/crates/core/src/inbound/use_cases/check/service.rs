//! The `check` use case's own helper: the runs the next report keeps and tool selection.

use super::types::{
    Against, CheckReport, CheckRequest, PlanDecision, PlannedTool, ReadFile, Reuse, RunReason,
    SelectedTools, SkipReason, TargetSelection, ToolRun,
};
use crate::application::accepted_state::types::LockChanges;
use crate::outbound::check_store::types::KeptReport;
use crate::outbound::junit::errors::JunitError;
use crate::outbound::junit::types::TestFailures;
use crate::outbound::repository::types::{ChangedPaths, MatchedTargets, Targets};
use crate::outbound::tools::types::{
    Captured, Completion, Ending, ExecutionTree, Invocation, ScheduledInvocation,
};
use asymptote_values::domain::judgement::service::{exit_status_tail, tail, tail_or_stdout};
use asymptote_values::domain::judgement::types::{
    Code, Failure, Judgement, Problem, Tail, TestFailure, TestLocation, Verdict,
};
use asymptote_values::domain::manifest::constants::MANIFEST;
use asymptote_values::domain::manifest::service::selects;
use asymptote_values::domain::manifest::types::{
    Groups, Output, Pathspec, ProductRoot, Running, Seconds, Target, Tool,
};
use asymptote_values::domain::operations::constants::LOCK_SEGMENT;
use asymptote_values::domain::operations::types::{Operation, OperationId, PerfRecord, Record};
use asymptote_values::domain::perf::types::PerfOutcome;
use asymptote_values::domain::renames::types::Head;
use asymptote_values::domain::reports::service::{failed, retained};
use asymptote_values::domain::reports::types::{DiagnosticText, FailureOutput, Scanned, Stamped};
use asymptote_values::domain::violations::service::{anchor, normalize, relative};
use asymptote_values::domain::violations::types::{
    Fingerprinted, Place, RepoPath, ToolId, Violation,
};

/// The runs the next report keeps: `scanned`, the completed runs of the configured tools not among `selected` that the
/// report before it held, so a check of some groups forgets nothing of the others.
pub(super) fn keeping(
    previous: &KeptReport,
    configured: &[Tool],
    selected: &[Tool],
    mut scanned: Vec<Scanned>,
) -> Vec<Scanned> {
    if let KeptReport::Kept(report) = previous {
        let ids = |tools: &[Tool]| tools.iter().map(|tool| tool.id.clone()).collect::<Vec<_>>();
        scanned.extend(retained(&report.scanned, &ids(configured), &ids(selected)));
    }
    scanned
}

/// The current scans as command answers, preserving captured failures independently of stored history.
pub(super) fn answered(scanned: &[Scanned]) -> Vec<ToolRun> {
    scanned
        .iter()
        .map(|scan| ToolRun {
            failure_output: scan.failure_output.clone(),
            run: scan.run.clone(),
            reuse: Reuse::Ran,
        })
        .collect()
}

/// Whether `tool` is allowed by the active `--tool` filter and not excluded by selection.
pub(super) fn allows_tool(only_tools: &[ToolId], excluded: &[ToolId], tool: &ToolId) -> Running {
    if !excluded.contains(tool) && (only_tools.is_empty() || only_tools.contains(tool)) {
        Running::Runs
    } else {
        Running::Skips
    }
}

/// Distinct manifest globs that can select a command from `request`'s chosen groups and tools, plus `lock_glob`.
pub(super) fn targets(tools: &[Tool], request: &CheckRequest, lock_glob: &Pathspec) -> Targets {
    let mut set: std::collections::BTreeSet<Pathspec> = tools
        .iter()
        .filter(|tool| {
            selects(&request.groups, &tool.groups) == Running::Runs
                && (request.tools.is_empty() || request.tools.contains(&tool.id))
        })
        .filter_map(|tool| match &tool.target {
            Target::Glob(glob) => Some(glob.clone()),
            Target::Always => None,
        })
        .collect();
    let _inserted = set.insert(lock_glob.clone());
    Targets(set)
}

/// Whether `changes` to the lock require `tool` to run.
pub(super) fn lock_runs(changes: &LockChanges, tool: &ToolId) -> Running {
    match changes {
        LockChanges::Tools(tools) if tools.contains(tool) => Running::Runs,
        LockChanges::None | LockChanges::Tools(_) => Running::Skips,
        LockChanges::All => Running::Runs,
    }
}

/// Decides whether `tool` runs or is skipped and why; single source of truth for `check` and `check --plan`.
pub(super) fn plan_tool(
    tool: &Tool,
    groups: &Groups,
    only_tools: &[ToolId],
    changes: Option<&ChangedPaths>,
    matched: &MatchedTargets,
    lock_changed: &LockChanges,
) -> PlanDecision {
    let group_ok = selects(groups, &tool.groups) == Running::Runs;
    let tool_ok = only_tools.is_empty() || only_tools.contains(&tool.id);
    match (group_ok, tool_ok) {
        (false, false) => return PlanDecision::Skip(SkipReason::OutsideGroupsAndTools),
        (false, true) => return PlanDecision::Skip(SkipReason::OutsideGroups),
        (true, false) => return PlanDecision::Skip(SkipReason::OutsideTools),
        (true, true) => {}
    }
    let lock_selected = lock_runs(lock_changed, &tool.id) == Running::Runs;
    match (changes, &tool.target) {
        (None | Some(ChangedPaths::Commits { .. }), Target::Always) => {
            PlanDecision::Run(RunReason::Untargeted)
        }
        (None, Target::Glob(_)) => PlanDecision::Run(RunReason::FullCheck),
        (Some(_), Target::Glob(target)) => {
            if let Some(matched_path) = matched.0.get(target) {
                PlanDecision::Run(RunReason::MatchedPath(matched_path.clone()))
            } else if lock_selected {
                PlanDecision::Run(RunReason::LockChanged)
            } else {
                PlanDecision::Skip(SkipReason::NoMatchedFiles)
            }
        }
        (Some(_), Target::Always) => {
            if lock_selected {
                PlanDecision::Run(RunReason::LockChanged)
            } else {
                PlanDecision::Skip(SkipReason::Untargeted)
            }
        }
    }
}

/// Builds the ordered plan entries for `configured` in manifest order.
pub(super) fn plan_entries(
    configured: &[Tool],
    request: &CheckRequest,
    changes: Option<&ChangedPaths>,
    selection: &TargetSelection,
) -> Vec<PlannedTool> {
    configured
        .iter()
        .map(|tool| PlannedTool {
            tool: tool.id.clone(),
            decision: plan_tool(
                tool,
                &request.groups,
                &request.tools,
                changes,
                &selection.matched,
                &selection.lock_changed,
            ),
        })
        .collect()
}

/// Splits `configured` into the tools this check runs and the tool ids whose records it excludes.
pub(super) fn select(
    configured: &[Tool],
    request: &CheckRequest,
    changes: Option<&ChangedPaths>,
    selection: &TargetSelection,
) -> SelectedTools {
    let mut tools = Vec::new();
    let mut excluded = Vec::new();
    for tool in configured {
        match plan_tool(
            tool,
            &request.groups,
            &request.tools,
            changes,
            &selection.matched,
            &selection.lock_changed,
        ) {
            PlanDecision::Run(_) => tools.push(tool.clone()),
            PlanDecision::Skip(_) => excluded.push(tool.id.clone()),
        }
    }
    SelectedTools { tools, excluded }
}

/// Exit-status tools can diagnose on either stream. Keep the existing `JUnit` fallback
/// and exclude SARIF and BMF payloads from diagnostics.
pub(super) fn diagnostic_tail(output: Output, stderr: &Captured, stdout: &Captured) -> Tail {
    match output {
        Output::ExitStatus => exit_status_tail(&Tail(stderr.0.clone()), &Tail(stdout.0.clone())),
        Output::Junit => tail_or_stdout(&Tail(stderr.0.clone()), &Tail(stdout.0.clone())),
        Output::Sarif | Output::Bmf => tail(&Tail(stderr.0.clone())),
    }
}

/// Normalizes a failing test case's reported source path relative to `root`, degrading empty paths to `Unknown`.
fn normalize_test_failure(root: &ProductRoot, failure: TestFailure) -> TestFailure {
    let base = normalize(&RepoPath(root.0.clone()));
    let clean = |path: RepoPath| {
        let rel = relative(&normalize(&path), &base);
        (!rel.0.is_empty()).then_some(rel)
    };
    let location = match failure.location {
        TestLocation::Unknown => TestLocation::Unknown,
        TestLocation::File(path) => clean(path).map_or(TestLocation::Unknown, TestLocation::File),
        TestLocation::Line(path, line) => {
            clean(path).map_or(TestLocation::Unknown, |rel| TestLocation::Line(rel, line))
        }
    };
    TestFailure {
        location,
        ..failure
    }
}

/// Interprets a `JUnit` tool's parsed output and exit code: returns `None` only when exit is 0 and the report has no
/// failures or errors; returns `Some(failure)` otherwise (fail-closed, never lockfiled).
pub(super) fn junit_failure(
    root: &ProductRoot,
    code: Code,
    stderr: &Captured,
    stdout: &Captured,
    parsed: Result<TestFailures, JunitError>,
) -> Option<Failure> {
    match parsed {
        Ok(found) if !found.0.is_empty() => Some(Failure::TestsFailed {
            failures: found
                .0
                .into_iter()
                .map(|item| normalize_test_failure(root, item))
                .collect(),
        }),
        Ok(_) if code.0 == 0_i32 => None,
        Ok(_) | Err(_) if code.0 != 0_i32 => Some(Failure::Exited {
            code,
            stderr: diagnostic_tail(Output::Junit, stderr, stdout),
        }),
        Ok(_) => None,
        Err(error) => Some(Failure::Unreadable {
            problem: Problem(error.to_string().into()),
            stderr: diagnostic_tail(Output::Junit, stderr, stdout),
        }),
    }
}

/// How a fix command failed, or `None` when it exited 0: fix commands carry no structured stdout, so an empty or
/// whitespace-only stderr falls back to stdout.
pub(super) fn fix_failure(completion: Completion, timeout: Seconds) -> Option<Failure> {
    if matches!(completion.ending, Ending::Exited(code) if code.0 == 0_i32) {
        return None;
    }
    let stderr = tail_or_stdout(&Tail(completion.stderr.0), &Tail(completion.stdout.0));
    Some(match completion.ending {
        Ending::Exited(code) => Failure::Exited {
            code: Code(code.0),
            stderr,
        },
        Ending::Signalled => Failure::Signalled { stderr },
        Ending::TimedOut => Failure::TimedOut { after: timeout },
        Ending::Unstartable(problem) => Failure::Unstartable(Problem(problem.0)),
    })
}

/// Collects and deduplicates the non-lock paths supporting a check judgement for store freshness stamping.
pub(super) fn touched_paths(
    mut repo_files: Vec<RepoPath>,
    violations: &[Violation],
    accepted: &[Record],
) -> Vec<RepoPath> {
    repo_files.retain(|path| !path.0.split('/').any(|part| part == LOCK_SEGMENT));
    repo_files.extend(violations.iter().map(|finding| finding.path.clone()));
    repo_files.extend(accepted.iter().map(|record| record.key.path.clone()));
    repo_files.push(RepoPath(MANIFEST.into()));
    repo_files.sort_unstable();
    repo_files.dedup();
    repo_files
}

/// Builds a failed [`Scanned`] retaining full captured stdout/stderr.
pub(super) fn failed_scan(
    tool: &ToolId,
    stdout: &Captured,
    stderr: &Captured,
    failure: Failure,
) -> Scanned {
    Scanned {
        failure_output: FailureOutput::Captured {
            stdout: DiagnosticText(stdout.0.clone()),
            stderr: DiagnosticText(stderr.0.clone()),
            inputs: Stamped::Unstamped,
        },
        ..failed(tool, failure)
    }
}

/// Extracts the exit code from `ending`, or returns the [`Failure`] for signals, timeouts, or launch failures.
pub(super) fn ending_code(
    tool: &Tool,
    ending: Ending,
    stdout: &Captured,
    stderr: &Captured,
) -> Result<Code, Failure> {
    match ending {
        Ending::Exited(code) => Ok(Code(code.0)),
        Ending::Signalled => Err(Failure::Signalled {
            stderr: diagnostic_tail(tool.output, stderr, stdout),
        }),
        Ending::TimedOut => Err(Failure::TimedOut {
            after: tool.timeout,
        }),
        Ending::Unstartable(problem) => Err(Failure::Unstartable(Problem(problem.0))),
    }
}

/// The base commit for comparing lock changes across `diff`.
pub(super) fn lock_base(diff: &ChangedPaths, head: &Head) -> Head {
    match diff {
        ChangedPaths::Commits { merge_base, .. } => Head::Commit(merge_base.clone()),
        ChangedPaths::WorkingTree | ChangedPaths::Staged | ChangedPaths::Files(_) => head.clone(),
    }
}

/// Resolves a line's fingerprint from a cached [`ReadFile`], falling back to `supplied`.
pub(super) fn line_fingerprint(
    file: Option<&ReadFile>,
    place: Place,
    supplied: Fingerprinted,
) -> Fingerprinted {
    file.and_then(|read| {
        let Ok(line) = usize::try_from(anchor(place).0) else {
            return None;
        };
        let index = line.checked_sub(1)?;
        read.lines.0.get(index).copied()
    })
    .map_or(supplied, Fingerprinted::Known)
}

/// Builds an unreadable-output failed [`Scanned`] for SARIF or BMF parse errors.
pub(super) fn unreadable_scan(
    tool: &ToolId,
    stdout: &Captured,
    stderr: &Captured,
    error: &dyn std::fmt::Display,
) -> Scanned {
    let cause = Failure::Unreadable {
        problem: Problem(error.to_string().into()),
        stderr: tail(&Tail(stderr.0.clone())),
    };
    failed_scan(tool, stdout, stderr, cause)
}

/// Builds a lock operation that appends improved perf records under `parents`.
pub(super) fn perf_operation(parents: Vec<OperationId>, perf: Vec<PerfRecord>) -> Operation {
    Operation {
        parents,
        covers: Vec::new(),
        accepted: Vec::new(),
        removed: Vec::new(),
        perf,
        perf_removed: Vec::new(),
    }
}

/// Builds a [`CheckReport`] for `CheckMode::Plan`, carrying only the planned tool decisions.
pub(super) fn plan_report(
    root: ProductRoot,
    against: Against,
    planned: Vec<PlannedTool>,
) -> CheckReport {
    CheckReport {
        root,
        runs: Vec::new(),
        outcome: Judgement::default(),
        verdict: Verdict::Pass,
        against,
        perf: PerfOutcome::default(),
        failed_fixes: Vec::new(),
        planned,
    }
}

/// Builds one [`ScheduledInvocation`] for `tool`.
pub(super) fn scheduled(
    root: &ProductRoot,
    tree: ExecutionTree,
    tool: &Tool,
) -> ScheduledInvocation {
    ScheduledInvocation {
        tool: tool.id.clone(),
        invocation: Invocation {
            tree,
            argv: tool.run.clone(),
            directory: root.clone(),
            timeout: tool.timeout,
        },
        isolation: tool.isolation.clone(),
    }
}
