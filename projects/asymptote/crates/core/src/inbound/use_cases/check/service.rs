//! The `check` use case's own helper: the runs the next report keeps and tool selection.

use super::types::{Reuse, SelectedTools, ToolRun};
use crate::application::accepted_state::types::LockChanges;
use crate::outbound::check_store::types::KeptReport;
use crate::outbound::repository::types::{ChangedPaths, Targets};
use crate::outbound::tools::types::{Captured, Completion, Ending};
use asymptote_values::domain::judgement::service::{tail, tail_or_stdout};
use asymptote_values::domain::judgement::types::{Code, Failure, Problem, Tail};
use asymptote_values::domain::manifest::service::selects;
use asymptote_values::domain::manifest::types::{Groups, Output, Running, Seconds, Target, Tool};
use asymptote_values::domain::reports::service::retained;
use asymptote_values::domain::reports::types::Scanned;
use asymptote_values::domain::violations::types::ToolId;

/// The runs the next report keeps: `scanned`, the completed runs of the configured tools not among `selected` that the
/// report before it held, so a check of some groups forgets nothing of the others.
pub(super) fn keeping(
    previous: &KeptReport,
    configured: &[Tool],
    selected: &[Tool],
    scanned: Vec<Scanned>,
) -> Vec<Scanned> {
    let ids = |tools: &[Tool]| {
        tools
            .iter()
            .map(|tool| tool.id.clone())
            .collect::<Vec<ToolId>>()
    };
    let mut kept = scanned;
    if let KeptReport::Kept(report) = previous {
        kept.extend(retained(&report.scanned, &ids(configured), &ids(selected)));
    }
    kept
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

/// Distinct manifest globs that can select a command from the chosen groups.
pub(super) fn targets(tools: &[Tool], groups: &Groups) -> Targets {
    Targets(
        tools
            .iter()
            .filter(|tool| selects(groups, &tool.groups) == Running::Runs)
            .filter_map(|tool| match &tool.target {
                Target::Glob(glob) => Some(glob.clone()),
                Target::Always => None,
            })
            .collect(),
    )
}

/// Whether `changes` to the lock require `tool` to run.
pub(super) fn lock_runs(changes: &LockChanges, tool: &ToolId) -> Running {
    match changes {
        LockChanges::None => Running::Skips,
        LockChanges::Tools(tools) if tools.contains(tool) => Running::Runs,
        LockChanges::Tools(_) => Running::Skips,
        LockChanges::All => Running::Runs,
    }
}

/// Splits `configured` into the tools this check runs and the tool ids whose records it excludes.
pub(super) fn select(
    configured: &[Tool],
    groups: &Groups,
    changes: Option<&ChangedPaths>,
    matched: &Targets,
    lock_changed: &LockChanges,
) -> SelectedTools {
    let mut tools = Vec::new();
    let mut excluded = Vec::new();
    for tool in configured {
        let eligible = selects(groups, &tool.groups) == Running::Runs;
        let lock_selected = lock_runs(lock_changed, &tool.id) == Running::Runs;
        let selected = eligible
            && match (changes, &tool.target) {
                (None, _) | (Some(ChangedPaths::Commits { .. }), Target::Always) => true,
                (Some(_), Target::Glob(target)) => matched.0.contains(target) || lock_selected,
                (Some(_), Target::Always) => lock_selected,
            };
        if selected {
            tools.push(tool.clone());
        } else {
            excluded.push(tool.id.clone());
        }
    }
    SelectedTools { tools, excluded }
}

/// The failure tail kept for `output`: `stderr` first, falling back to `stdout` for exit-status tools whose `stderr`
/// says nothing. Structured outputs keep `stderr` alone so machine payloads are not dumped as text.
pub(super) fn diagnostic_tail(output: Output, stderr: &Captured, stdout: &Captured) -> Tail {
    match output {
        Output::ExitStatus => tail_or_stdout(&Tail(stderr.0.clone()), &Tail(stdout.0.clone())),
        Output::Sarif | Output::Bmf => tail(&Tail(stderr.0.clone())),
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
