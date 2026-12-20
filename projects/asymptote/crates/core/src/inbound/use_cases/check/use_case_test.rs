// ignore: idiomatic.arch/file-length - the use-case spec places one use_case_test.rs per use case and no second one: its case table proves every promise of check over the fakes, the store's lifecycle among them (unchanged inputs still run each command, fresh checks observe edits, a refused write keeps the store), and the rows share one scenario and one runner.
//! What the `check` use case promises, against the fakes of the ports it calls.

use super::errors::CheckError;
use super::fixtures::{
    LOG, Scenario, after_a_commit, down, down_request, improved, improving, reading_a_range,
    request, scenario, two_tools, up, up_request, use_case, with_sarif,
};
use super::interface::CheckUseCase as _;
use super::types::{Against, CheckRequest, Fixing, Reuse};
use crate::cases::{Case, CaseName, Expect, Selection, Word, run};
use crate::domain::ratchet::service::accepting;
use crate::inbound::use_cases::down::interface::DownUseCase as _;
use crate::inbound::use_cases::up::interface::UpUseCase as _;
use crate::outbound::check_store::types::KeptReport;
use crate::outbound::lock::interface::LockPort as _;
use crate::outbound::sarif::fixtures::fake::{SarifFake, reading};
use asymptote_values::domain::judgement::types::Status;
use asymptote_values::domain::manifest::types::{Pathspec, ProductRoot, Target};
use asymptote_values::domain::operations::types::{Day, Operation, Provenance, Reason, Revision};
use asymptote_values::domain::reports::service::failures;
use asymptote_values::domain::selection::types::Selectors;

/// Which `JUnit` test-output scenario runs.
#[derive(Clone, Copy, Debug)]
enum JunitScene {
    /// Exits 0 with zero failures: passes and records no lock entries.
    Pass,
    /// Exits 1 with failing test cases: reports normalized structured failures and blocks `up`.
    Fail,
    /// Exits 0 with a `<failure>` in its XML: fails closed.
    ZeroExitWithFailure,
    /// Exits non-zero with corrupt XML and empty stderr: falls back to stdout tail.
    NonZeroCorruptFallbackStdout,
    /// Exits 0 with corrupt XML: fails closed as unreadable.
    ZeroExitCorruptUnreadable,
}

/// What happens before the check that is judged.
#[derive(Clone, Copy, Debug)]
enum Scene {
    /// Nothing: the first check.
    First,
    /// A stdout-only exit failure must retain output and rerun unchanged inputs.
    StdoutFailure,
    /// Long stderr must retain early diagnostics as well as the display tail.
    LongStderrFailure,
    /// An exit-status failure labels both streams when both contain diagnostics.
    ExitStatusBothStreams,
    /// An exit-status tool with empty stderr falls back to the tail of stdout.
    ExitStatusEmptyStderrUsesStdoutTail,
    /// An exit-status tool with whitespace-only stderr falls back to stdout.
    ExitStatusWhitespaceStderrUsesStdout,
    /// An exit-status tool with both stderr and stdout empty leaves the tail empty.
    ExitStatusBothEmpty,
    /// A BMF tool exiting non-zero with empty stderr does not dump stdout into the tail.
    BmfExitDoesNotDumpStdout,
    /// A failing fix command with empty stderr falls back to stdout.
    FixEmptyStderrUsesStdout,
    /// A `JUnit` tool scenario.
    Junit(JunitScene),
    /// A check, then nothing moves.
    Warm,
    /// A check, then the file the tool reads is edited.
    Edited,
    /// A check of a tool that reads a git range, then nothing moves.
    RangeKept,
    /// A check of a tool that reads a git range, then the commit it names moves.
    RangeMoved,
    /// Both violations recorded in the lock.
    Accepted,
    /// The tool's output is no SARIF log.
    Unreadable,
    /// Judged against the working-tree lock under `--diff <ref>`, with nothing accepted.
    Since,
    /// Judged under `--diff <ref>` after accepting findings into the working-tree lock.
    SinceAccepted,
    /// Judged under `--diff <ref>` after resolving findings without draining the working-tree lock.
    SinceResolvedStale,
    /// Judged under `--diff <ref>` after resolving findings and draining the working-tree lock.
    SinceResolvedDrained,
    /// Two targeted tools under `--diff <ref>` when only the lockfile changed for `lint`.
    SinceLockOnly,
    /// Started where no product is.
    Nowhere,
    /// Judged against another branch in a tree with no commit.
    Detached,
    /// Both the worktree rename lookup and the lock graph fail.
    DualFailure,
    /// A perf measure below its best, in a plain check.
    ImprovedPlain,
    /// The same, in a check that fixes.
    ImprovedFixing,
    /// The same, in a check judged against a revision.
    ImprovedSince,
    /// A check, then nothing moves: how many file contents the second check read.
    Unread,
    /// Two tools reading different directories checked, then a file only `docs` reads is edited.
    OneInputEdited,
    /// A check, then nineteen more, the file the tool reads edited before every other one.
    ManyRuns,
    /// A check, then an edit, then a check whose store cannot be saved.
    SaveRefused,
    /// A check, then an edit, then a check in which the tool's output is no SARIF log.
    FailedAfterWarm,
    /// Two tools checked, then a file only `docs` reads is edited and `docs` prints no SARIF log: a check, `up`, and
    /// a second check.
    FailureBesideSuccess,
    /// A `higher-is-better` measure regresses below its floor, `up --tool` accepts the new lower median, and the next check passes.
    HigherIsBetterRegressedUp,
    /// A `higher-is-better` measure improves above its best and rewrites the lock upward.
    HigherIsBetterImproved,
    /// `--tool` selects only named tools (combinable with `--groups`), never running or judging unselected tools.
    ToolScoped,
    /// `CheckMode::Plan` resolves every tool's `RUN`/`SKIP` decision with zero tool executions and zero lock writes.
    PlanSelection,
    /// An improved perf measure under `Writing::DryRun` withholds lock rewrites.
    ImprovedDryRun,
    /// `check` forwards manifest `jobs`, `--jobs` overrides, and per-tool isolation rules to `ToolsPort::run_batch`.
    ParallelBatchForwarding,
    /// End-to-end `check` over the real subprocess adapter produces identical manifest-ordered reports at `jobs = 3` and `jobs = 1`.
    ParallelSubprocessDeterminism,
}

/// `new/accepted/resolved verdict runs`, the tools' runs counted.
type Input = Scene;
type Value = std::borrow::Cow<'static, str>;
type Failure = CheckError;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("higher_is_better_regression_is_accepted_by_up_and_then_passes"),
        word: Word::Succeeds,
        input: || Scene::HigherIsBetterRegressedUp,
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "Changed regressed 1 HigherIsBetter; up 1 best 72; then Pass",
        )),
    },
    Case {
        name: CaseName("higher_is_better_improvement_rewrites_best_upward"),
        word: Word::Succeeds,
        input: || Scene::HigherIsBetterImproved,
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "Pass improved 1 HigherIsBetter; best 85; operations 2",
        )),
    },
    Case {
        name: CaseName("tool_filter_runs_and_judges_only_named_tools"),
        word: Word::Succeeds,
        input: || Scene::ToolScoped,
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "single: lint (1 resolved, 0 stale); pair: lint+style (2 resolved); empty-intersection: 0 runs",
        )),
    },
    Case {
        name: CaseName("check_plan_resolves_selection_without_running_tools_or_writing_locks"),
        word: Word::Succeeds,
        input: || Scene::PlanSelection,
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "diff: clippy=untargeted, affected=matched:crates/a/src/lib.rs, e2e=no-match, memory=out-groups; intersected: clippy=out-tools, affected=matched:crates/a/src/lib.rs, e2e=out-tools, memory=out-both; ran 0; locks 0; saves 0",
        )),
    },
    Case {
        name: CaseName("check_dry_run_withholds_perf_lock_rewrite"),
        word: Word::Succeeds,
        input: || Scene::ImprovedDryRun,
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "Pass improved 1 Withheld; operations 1",
        )),
    },
    Case {
        name: CaseName("check_forwards_jobs_overrides_and_tool_isolation_into_batch"),
        word: Word::Succeeds,
        input: || Scene::ParallelBatchForwarding,
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "default 1; manifest 4; override-serial 1; override-parallel 3; isolations Shared,Locked(cargo),Exclusive",
        )),
    },
    Case {
        name: CaseName("parallel_subprocess_check_matches_serial_report_deterministically"),
        word: Word::Succeeds,
        input: || Scene::ParallelSubprocessDeterminism,
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "order slow,fast,mid; equal-to-serial true; lock-order preserved",
        )),
    },
    Case {
        name: CaseName("stdout_only_failure_is_retained_and_never_reused"),
        word: Word::Succeeds,
        input: || Scene::StdoutFailure,
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "retained full streams; failed twice",
        )),
    },
    Case {
        name: CaseName("long_stderr_is_retained_beyond_its_display_tail"),
        word: Word::Succeeds,
        input: || Scene::LongStderrFailure,
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "retained full streams; failed twice",
        )),
    },
    Case {
        name: CaseName("exit_status_tool_labels_both_diagnostic_streams"),
        word: Word::Succeeds,
        input: || Scene::ExitStatusBothStreams,
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "[stderr]\nstderr error\n[stdout]\nstdout detail",
        )),
    },
    Case {
        name: CaseName("exit_status_tool_falls_back_to_stdout_tail_when_stderr_is_empty"),
        word: Word::Succeeds,
        input: || Scene::ExitStatusEmptyStderrUsesStdoutTail,
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "tail 20 lines; starts line 11; ends FAILED ci/foo_test.py:42",
        )),
    },
    Case {
        name: CaseName("exit_status_tool_falls_back_to_stdout_when_stderr_is_whitespace_only"),
        word: Word::Succeeds,
        input: || Scene::ExitStatusWhitespaceStderrUsesStdout,
        expect: Expect::Value(std::borrow::Cow::Borrowed("FAILED ci/ws_test.py:9")),
    },
    Case {
        name: CaseName("exit_status_tool_leaves_tail_empty_when_both_streams_are_empty"),
        word: Word::Succeeds,
        input: || Scene::ExitStatusBothEmpty,
        expect: Expect::Value(std::borrow::Cow::Borrowed("empty")),
    },
    Case {
        name: CaseName("bmf_exit_failure_does_not_dump_stdout_into_tail"),
        word: Word::Succeeds,
        input: || Scene::BmfExitDoesNotDumpStdout,
        expect: Expect::Value(std::borrow::Cow::Borrowed("empty")),
    },
    Case {
        name: CaseName("failing_fix_command_falls_back_to_stdout_when_stderr_is_empty"),
        word: Word::Succeeds,
        input: || Scene::FixEmptyStderrUsesStdout,
        expect: Expect::Value(std::borrow::Cow::Borrowed("cannot fix on stdout")),
    },
    Case {
        name: CaseName("junit_passing_report_passes_without_lockfile_records"),
        word: Word::Succeeds,
        input: || Scene::Junit(JunitScene::Pass),
        expect: Expect::Value(std::borrow::Cow::Borrowed("Pass; lock 0")),
    },
    Case {
        name: CaseName("junit_failing_report_normalizes_paths_and_refuses_lockfiling"),
        word: Word::Succeeds,
        input: || Scene::Junit(JunitScene::Fail),
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "Undetermined; tests/a.py:12; up refused; lock 0",
        )),
    },
    Case {
        name: CaseName("junit_zero_exit_with_xml_failure_fails_closed"),
        word: Word::Succeeds,
        input: || Scene::Junit(JunitScene::ZeroExitWithFailure),
        expect: Expect::Value(std::borrow::Cow::Borrowed("Undetermined; 1 failure")),
    },
    Case {
        name: CaseName("junit_nonzero_exit_with_corrupt_xml_falls_back_to_stdout"),
        word: Word::Succeeds,
        input: || Scene::Junit(JunitScene::NonZeroCorruptFallbackStdout),
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "Exited 2: syntax error on stdout",
        )),
    },
    Case {
        name: CaseName("junit_zero_exit_with_corrupt_xml_fails_closed_as_unreadable"),
        word: Word::Succeeds,
        input: || Scene::Junit(JunitScene::ZeroExitCorruptUnreadable),
        expect: Expect::Value(std::borrow::Cow::Borrowed("Unreadable")),
    },
    Case {
        name: CaseName("worktree_failure_precedes_a_simultaneously_invalid_lock"),
        word: Word::Fails,
        input: || Scene::DualFailure,
        expect: Expect::Refusal(|error| {
            if matches!(error, CheckError::Repository(crate::outbound::repository::errors::RepositoryError::Failed { reason }) if reason == "worktree unavailable")
            {
                Selection::Matches
            } else {
                Selection::Differs
            }
        }),
    },
    Case {
        name: CaseName("a_plain_check_rewrites_an_improved_best_in_the_lock"),
        word: Word::Succeeds,
        input: || Scene::ImprovedPlain,
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "improved 1 Written; operations 2",
        )),
    },
    Case {
        name: CaseName("a_check_that_fixes_never_writes_the_lock"),
        word: Word::Succeeds,
        input: || Scene::ImprovedFixing,
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "improved 1 Withheld; operations 1",
        )),
    },
    Case {
        name: CaseName("a_check_against_a_revision_never_writes_the_lock"),
        word: Word::Succeeds,
        input: || Scene::ImprovedSince,
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "improved 1 Withheld; operations 1",
        )),
    },
    Case {
        name: CaseName("many_runs_in_a_row_leave_a_bounded_number_of_files"),
        word: Word::Succeeds,
        input: || Scene::ManyRuns,
        expect: Expect::Value(std::borrow::Cow::Borrowed("bounded")),
    },
    Case {
        name: CaseName("a_first_check_reports_every_violation_as_new"),
        word: Word::Succeeds,
        input: || Scene::First,
        expect: Expect::Value(std::borrow::Cow::Borrowed("2/0/0 Changed ran 1")),
    },
    Case {
        name: CaseName("a_check_whose_tree_did_not_move_executes_again"),
        word: Word::Succeeds,
        input: || Scene::Warm,
        expect: Expect::Value(std::borrow::Cow::Borrowed("2/0/0 Changed ran 2")),
    },
    Case {
        name: CaseName("a_tool_that_reads_a_git_range_runs_while_its_commits_did_not_move"),
        word: Word::Succeeds,
        input: || Scene::RangeKept,
        expect: Expect::Value(std::borrow::Cow::Borrowed("2/0/0 Changed ran 2")),
    },
    Case {
        name: CaseName("a_tool_that_reads_a_git_range_runs_again_when_a_commit_of_it_moved"),
        word: Word::Succeeds,
        input: || Scene::RangeMoved,
        expect: Expect::Value(std::borrow::Cow::Borrowed("2/0/0 Changed ran 2")),
    },
    Case {
        name: CaseName("a_check_after_an_edit_runs_the_tool_again"),
        word: Word::Succeeds,
        input: || Scene::Edited,
        expect: Expect::Value(std::borrow::Cow::Borrowed("2/0/0 Changed ran 2")),
    },
    Case {
        name: CaseName("violations_the_lock_accepts_pass"),
        word: Word::Succeeds,
        input: || Scene::Accepted,
        expect: Expect::Value(std::borrow::Cow::Borrowed("0/2/0 Pass ran 2")),
    },
    Case {
        name: CaseName("against_an_empty_working_tree_lock_under_diff_both_are_introduced"),
        word: Word::Succeeds,
        input: || Scene::Since,
        expect: Expect::Value(std::borrow::Cow::Borrowed("2/0/0 Changed ran 1")),
    },
    Case {
        name: CaseName("diff_passes_when_working_tree_lock_accepts_the_findings"),
        word: Word::Succeeds,
        input: || Scene::SinceAccepted,
        expect: Expect::Value(std::borrow::Cow::Borrowed("0/2/0 Pass ran 2")),
    },
    Case {
        name: CaseName("diff_fails_when_resolved_findings_remain_in_working_tree_lock"),
        word: Word::Succeeds,
        input: || Scene::SinceResolvedStale,
        expect: Expect::Value(std::borrow::Cow::Borrowed("0/0/2 Changed ran 2")),
    },
    Case {
        name: CaseName("diff_passes_after_down_drains_resolved_findings_from_working_tree_lock"),
        word: Word::Succeeds,
        input: || Scene::SinceResolvedDrained,
        expect: Expect::Value(std::borrow::Cow::Borrowed("0/0/0 Pass ran 3")),
    },
    Case {
        name: CaseName("diff_runs_only_the_targeted_tool_whose_lock_changed"),
        word: Word::Succeeds,
        input: || Scene::SinceLockOnly,
        expect: Expect::Value(std::borrow::Cow::Borrowed("ran lint; verdict Changed")),
    },
    Case {
        name: CaseName("a_tool_whose_output_is_no_log_leaves_the_run_undetermined"),
        word: Word::Succeeds,
        input: || Scene::Unreadable,
        expect: Expect::Value(std::borrow::Cow::Borrowed("0/0/0 Undetermined ran 1")),
    },
    Case {
        name: CaseName("an_unchanged_file_stat_reuses_only_its_freshness_digest"),
        word: Word::Succeeds,
        input: || Scene::Unread,
        expect: Expect::Value(std::borrow::Cow::Borrowed("ran; 0 contents read")),
    },
    Case {
        name: CaseName("an_edit_still_runs_every_selected_tool"),
        word: Word::Succeeds,
        input: || Scene::OneInputEdited,
        expect: Expect::Value(std::borrow::Cow::Borrowed("lint ran, docs ran")),
    },
    Case {
        name: CaseName(
            "a_check_whose_store_cannot_be_saved_still_answers_and_keeps_the_previous_store",
        ),
        word: Word::Succeeds,
        input: || Scene::SaveRefused,
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "2/0/0 Changed ran 2; store kept",
        )),
    },
    Case {
        name: CaseName("a_check_in_which_a_tool_fails_keeps_the_failure_and_rechecks_after_repair"),
        word: Word::Succeeds,
        input: || Scene::FailedAfterWarm,
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "failed true; failure kept true; reran after the edit is undone true",
        )),
    },
    Case {
        name: CaseName(
            "after_a_failing_check_up_reports_the_failed_tool_and_other_selected_tools_run_again",
        ),
        word: Word::Succeeds,
        input: || Scene::FailureBesideSuccess,
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "check: lint ran, docs failed; up: 1 tool(s) failed in the last check, `docs` among them; again: lint ran, docs failed; lint ran 2",
        )),
    },
    Case {
        name: CaseName("a_place_with_no_product_above_it_is_refused"),
        word: Word::Refuses,
        input: || Scene::Nowhere,
        expect: Expect::Refusal(|error| {
            if matches!(error, CheckError::Manifest(_)) {
                Selection::Matches
            } else {
                Selection::Differs
            }
        }),
    },
    Case {
        name: CaseName("since_in_a_tree_with_no_commit_is_refused"),
        word: Word::Refuses,
        input: || Scene::Detached,
        expect: Expect::error(CheckError::NoHead),
    },
];

fn said(scenario: &Scenario, check: CheckRequest) -> Result<String, Failure> {
    let before = scenario.store.kept();
    let saves = scenario
        .store
        .saves
        .load(std::sync::atomic::Ordering::Relaxed);
    let report = match use_case(scenario).check(check) {
        Ok(report) => report,
        Err(error) => {
            assert_eq!(scenario.store.kept(), before);
            assert_eq!(
                scenario
                    .store
                    .saves
                    .load(std::sync::atomic::Ordering::Relaxed),
                saves
            );
            return Err(error);
        }
    };
    let reuse = match report.runs.first().map(|run| run.reuse) {
        Some(Reuse::Reused) => "reused",
        Some(Reuse::Ran) | None => "ran",
    };
    let outcome = &report.outcome;
    Ok(format!(
        "{}/{}/{} {:?} {reuse} {}",
        outcome.new.len(),
        outcome.accepted.len(),
        outcome.resolved.len(),
        report.verdict,
        scenario.tools.ran().len()
    ))
}

fn initial(scene: Input) -> Scenario {
    match scene {
        Scene::DualFailure => Scenario {
            repository: std::sync::Arc::new(
                crate::outbound::repository::fixtures::fake::RepositoryFake {
                    worktree: Err(
                        crate::outbound::repository::errors::RepositoryError::Failed {
                            reason: "worktree unavailable".into(),
                        },
                    ),
                    ..crate::outbound::repository::fixtures::fake::RepositoryFake::default()
                },
            ),
            ..scenario()
        },
        Scene::StdoutFailure | Scene::LongStderrFailure => {
            let mut tools = crate::outbound::tools::fixtures::fake::ToolsFake::default().answering(
                "lint",
                2,
                "diagnostic only on stdout",
            );
            if matches!(scene, Scene::LongStderrFailure) {
                for answer in tools.answers.values_mut() {
                    answer.stderr = crate::outbound::tools::types::Captured(
                        "first important error\n".repeat(400).into(),
                    );
                }
            }
            Scenario {
                tools: std::sync::Arc::new(tools),
                ..scenario()
            }
        }
        Scene::ExitStatusBothStreams => exit_tail_scenario(
            asymptote_values::domain::manifest::types::Output::ExitStatus,
            "stdout detail\n",
            "stderr error\n",
        ),
        Scene::ExitStatusEmptyStderrUsesStdoutTail => {
            let mut lines: Vec<String> = (1_usize..=29_usize)
                .map(|index| format!("line {index}"))
                .collect();
            lines.push("FAILED ci/foo_test.py:42".to_owned());
            exit_tail_scenario(
                asymptote_values::domain::manifest::types::Output::ExitStatus,
                &lines.join("\n"),
                "",
            )
        }
        Scene::ExitStatusWhitespaceStderrUsesStdout => exit_tail_scenario(
            asymptote_values::domain::manifest::types::Output::ExitStatus,
            "FAILED ci/ws_test.py:9\n",
            "  \n\t \r\n ",
        ),
        Scene::ExitStatusBothEmpty => exit_tail_scenario(
            asymptote_values::domain::manifest::types::Output::ExitStatus,
            "",
            "",
        ),
        Scene::BmfExitDoesNotDumpStdout => exit_tail_scenario(
            asymptote_values::domain::manifest::types::Output::Bmf,
            r#"{"bench":{"measure":{"value":1.0}}}"#,
            "",
        ),
        Scene::FixEmptyStderrUsesStdout => {
            let mut built = super::fixtures::fixing(
                crate::outbound::tools::types::Ending::Exited(
                    crate::outbound::tools::types::ExitCode(2),
                ),
                "",
            );
            let tools = crate::outbound::tools::fixtures::fake::ToolsFake::default()
                .answering("lint", 1, LOG)
                .answering("lint-fix", 2, "cannot fix on stdout\n");
            built.tools = std::sync::Arc::new(tools);
            built
        }
        Scene::Junit(kind) => junit_initial(kind),
        Scene::Unreadable => with_sarif(scenario(), SarifFake::default()),
        Scene::Detached => {
            let detached = scenario();
            Scenario {
                repository: std::sync::Arc::new(
                    crate::outbound::repository::fixtures::fake::RepositoryFake {
                        head: asymptote_values::domain::renames::types::Head::Detached,
                        ..crate::outbound::repository::fixtures::fake::RepositoryFake::default()
                    },
                ),
                ..detached
            }
        }
        Scene::RangeKept | Scene::RangeMoved => reading_a_range(),
        Scene::OneInputEdited | Scene::FailureBesideSuccess | Scene::SinceLockOnly => two_tools(),
        Scene::ImprovedPlain | Scene::ImprovedFixing | Scene::ImprovedSince => improving(),
        Scene::HigherIsBetterRegressedUp => higher_is_better_scenario(72.0),
        Scene::HigherIsBetterImproved | Scene::ImprovedDryRun => higher_is_better_scenario(85.0),
        Scene::First
        | Scene::Warm
        | Scene::Edited
        | Scene::Accepted
        | Scene::Since
        | Scene::SinceAccepted
        | Scene::SinceResolvedStale
        | Scene::SinceResolvedDrained
        | Scene::Unread
        | Scene::SaveRefused
        | Scene::FailedAfterWarm
        | Scene::ManyRuns
        | Scene::Nowhere
        | Scene::ToolScoped
        | Scene::PlanSelection
        | Scene::ParallelBatchForwarding
        | Scene::ParallelSubprocessDeterminism => scenario(),
    }
}

/// Runs the first check of a scene, which records its findings, so it must have answered.
fn warm(scenario: &Scenario) -> Result<(), Failure> {
    assert!(
        !said(scenario, request())?.is_empty(),
        "the first check answers"
    );
    Ok(())
}

/// Both invocations execute and judge the same finding independently.
fn warm_as_cold(scenario: &Scenario) -> Result<String, Failure> {
    let cold = use_case(scenario).check(request())?;
    let warm = use_case(scenario).check(request())?;
    assert_eq!(scenario.tools.ran().len(), 2);
    assert_eq!(cold, warm);
    Ok(format!(
        "{}/{}/{} {:?} ran {}",
        warm.outcome.new.len(),
        warm.outcome.accepted.len(),
        warm.outcome.resolved.len(),
        warm.verdict,
        scenario.tools.ran().len()
    ))
}

/// How many file contents a check reads when nothing moved since the one before it.
fn unread(scenario: &Scenario) -> Result<String, Failure> {
    warm(scenario)?;
    let before = scenario
        .sources
        .reads
        .load(std::sync::atomic::Ordering::Relaxed);
    let second = use_case(scenario).check(request())?;
    let reused = second.runs.iter().all(|run| run.reuse == Reuse::Reused);
    Ok(format!(
        "{}; {} contents read",
        if reused { "reused" } else { "ran" },
        scenario
            .sources
            .reads
            .load(std::sync::atomic::Ordering::Relaxed)
            - before
    ))
}

/// Which tools run again when a file only `docs` reads is edited.
fn one_input_edited(scenario: &Scenario) -> Result<String, Failure> {
    warm(scenario)?;
    scenario.sources.write("docs/guide.md", "# Guide, edited\n");
    let second = use_case(scenario).check(request())?;
    Ok(second
        .runs
        .iter()
        .map(|run| {
            let reuse = match run.reuse {
                Reuse::Reused => "reused",
                Reuse::Ran => "ran",
            };
            format!("{} {reuse}", run.run.tool.0)
        })
        .collect::<Vec<_>>()
        .join(", "))
}

/// Whether many checks in a row, the tool's file edited before every other one, leave the store keeping no more files
/// than the first check did and the lock holding no more operations: a check keeps one record a file it stamps, and
/// writes the lock only for a perf best it improves.
fn many_runs(scenario: &Scenario) -> Result<String, Failure> {
    warm(scenario)?;
    let files = scenario.store.kept().recorded.files.len();
    let operations = scenario.lock.held().len();
    for round in 1_u32..20 {
        let text = if round % 2 == 0 {
            "fn a() {}\n"
        } else {
            "fn a() {}\nfn b() {}\n"
        };
        scenario.sources.write("src/a.rs", text);
        let checked = use_case(scenario).check(request())?;
        if checked.runs.is_empty()
            || scenario.store.kept().recorded.files.len() > files
            || scenario.lock.held().len() > operations
        {
            return Ok(format!("grew at run {round}"));
        }
    }
    Ok("bounded".to_owned())
}

/// A check whose store cannot be saved, after an edit.
fn save_refused(scenario: Scenario) -> Result<String, Failure> {
    warm(&scenario)?;
    scenario.sources.write("src/a.rs", "fn a() {}\n");
    let refusing = Scenario {
        store: std::sync::Arc::new(
            crate::outbound::check_store::fixtures::fake::CheckStoreFake {
                stored: std::sync::Mutex::new(scenario.store.kept()),
                refusing: true,
                ..crate::outbound::check_store::fixtures::fake::CheckStoreFake::default()
            },
        ),
        ..scenario
    };
    let before = refusing.store.kept();
    let answer = said(&refusing, request())?;
    Ok(if refusing.store.kept() == before {
        format!("{answer}; store kept")
    } else {
        format!("{answer}; store rewritten")
    })
}

/// A failed result remains visible until a fresh check succeeds.
fn failed_after_warm(scenario: Scenario) -> Result<String, Failure> {
    warm(&scenario)?;
    let completing = std::sync::Arc::clone(&scenario.sarif);
    scenario.sources.write("src/a.rs", "fn a() {}\n");
    let failing = with_sarif(scenario, SarifFake::default());
    let report = use_case(&failing).check(request())?;
    let failed = report
        .runs
        .iter()
        .any(|run| matches!(run.run.status, Status::Failed(_)));
    let recorded = match failing.store.kept().report {
        KeptReport::Kept(kept) => !failures(&kept).is_empty(),
        KeptReport::Nothing => false,
    };
    let restored = Scenario {
        sarif: completing,
        ..failing
    };
    restored.sources.write("src/a.rs", "fn a() {}\nfn b() {}\n");
    let again = use_case(&restored).check(request())?;
    let reran = again
        .runs
        .iter()
        .all(|run| run.reuse == Reuse::Ran && matches!(run.run.status, Status::Completed));
    Ok(format!(
        "failed {failed}; failure kept {recorded}; reran after the edit is undone {reran}"
    ))
}

/// Two tools checked, then a file only `docs` reads is edited and `docs` prints no SARIF log: what the check after
/// the edit did with each tool, what `up` says after it, what a second check did with each tool, and how often `lint`
/// ran across both. The failed run stays visible to `up` and the successful tool runs both times.
fn failure_beside_success(scenario: Scenario) -> Result<String, Failure> {
    warm(&scenario)?;
    scenario.sources.write("docs/guide.md", "# Guide, edited\n");
    let failing = Scenario {
        tools: std::sync::Arc::new(
            crate::outbound::tools::fixtures::fake::ToolsFake::default()
                .answering("lint", 1, LOG)
                .answering("docs", 1, "docs-unreadable"),
        ),
        ..scenario
    };
    let each = |report: &super::types::CheckReport| {
        report
            .runs
            .iter()
            .map(|run| {
                let how = match (&run.run.status, run.reuse) {
                    (Status::Failed(_), _) => "failed",
                    (_, Reuse::Reused) => "reused",
                    (_, Reuse::Ran) => "ran",
                };
                format!("{} {how}", run.run.tool.0)
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    let checked = each(&use_case(&failing).check(request())?);
    let refused = match up(&failing).up(up_request(Selectors::default())) {
        Ok(report) => format!("accepted {report:?}"),
        Err(error) => error.to_string(),
    };
    let again = each(&use_case(&failing).check(request())?);
    let lint = failing
        .tools
        .ran()
        .iter()
        .filter(|argv| argv.0.first().is_some_and(|program| &*program.0 == "lint"))
        .count();
    Ok(format!(
        "check: {checked}; up: {refused}; again: {again}; lint ran {lint}"
    ))
}

/// Full failure streams survive the pipeline while the terminal tail and cache rules remain unchanged.
fn captured_failure(scenario: &Scenario, scene: Scene) -> Result<String, Failure> {
    let first = use_case(scenario).check(request())?;
    let second = use_case(scenario).check(request())?;
    assert_eq!(
        scenario.tools.ran().len(),
        2,
        "failed output never becomes reusable"
    );
    assert!(
        first
            .runs
            .iter()
            .chain(&second.runs)
            .all(|run| matches!(run.run.status, Status::Failed(_)) && run.reuse == Reuse::Ran),
        "both verdict inputs remain failed"
    );
    let expected_stderr = if matches!(scene, Scene::LongStderrFailure) {
        "first important error\n".repeat(400)
    } else {
        String::new()
    };
    let Some(run) = first.runs.first() else {
        panic!("one failed tool");
    };
    let asymptote_values::domain::reports::types::FailureOutput::Captured {
        stdout,
        stderr,
        inputs,
    } = &run.failure_output
    else {
        panic!("current failed completion is captured");
    };
    assert_eq!(
        stdout.0.as_ref(),
        "diagnostic only on stdout",
        "stdout is not discarded"
    );
    assert_eq!(
        stderr.0.as_ref(),
        expected_stderr,
        "stderr is not truncated"
    );
    let Status::Failed(asymptote_values::domain::judgement::types::Failure::Exited {
        stderr: displayed,
        ..
    }) = &run.run.status
    else {
        panic!("exit failure");
    };
    if matches!(scene, Scene::LongStderrFailure) {
        assert!(
            displayed.0.len() < stderr.0.len(),
            "the terminal tail stays bounded independently of the full capture"
        );
    } else {
        assert!(
            displayed.0.is_empty(),
            "a SARIF tool exiting non-zero with empty stderr does not dump stdout into the tail"
        );
    }
    assert!(
        matches!(
            inputs,
            asymptote_values::domain::reports::types::Stamped::Unstamped
        ),
        "a newly captured failure requires no cache stamp"
    );
    Ok("retained full streams; failed twice".into())
}

/// Two targeted tools (`lint` on `src/**`, `docs` on `docs/**`) where only `.asymptote/operations/**` changed,
/// adding a bogus lock record for `lint`: `--diff` runs only `lint` and catches the stale lock entry.
fn since_lock_only(scenario: Scenario) -> Result<String, Failure> {
    let mut manifest = crate::outbound::manifest::fixtures::fake::ManifestFake::of(
        super::fixtures::ROOT,
        &["lint", "docs"],
    );
    for tool in &mut manifest.manifest.tools {
        tool.target = match &*tool.id.0 {
            "lint" => Target::Glob(Pathspec("src/**".into())),
            _ => Target::Glob(Pathspec("docs/**".into())),
        };
    }
    let first = use_case(&scenario).check(request())?;
    let lint_only: Vec<_> = first
        .outcome
        .new
        .iter()
        .filter(|finding| &*finding.tool.0 == "lint")
        .cloned()
        .collect();
    let lock = std::sync::Arc::clone(&scenario.lock);
    let made = accepting(
        &[],
        &lint_only,
        &Provenance::Unknown,
        &Day("2026-10-19".into()),
        Some(&Reason("bogus".into())),
        &|key| lock.id(key),
    );
    lock.append(&Operation {
        parents: Vec::new(),
        covers: Vec::new(),
        accepted: made.records,
        removed: Vec::new(),
        perf: Vec::new(),
        perf_removed: Vec::new(),
    })?;
    let targeted = Scenario {
        manifest: std::sync::Arc::new(manifest),
        sarif: std::sync::Arc::new(reading(LOG, Vec::new())),
        repository: std::sync::Arc::new(
            crate::outbound::repository::fixtures::fake::RepositoryFake {
                changed_target_paths: [(
                    Pathspec(".asymptote/operations/**".into()),
                    asymptote_values::domain::violations::types::RepoPath(
                        ".asymptote/operations/op.lock".into(),
                    ),
                )]
                .into(),
                files: vec![
                    asymptote_values::domain::violations::types::RepoPath("docs/guide.md".into()),
                    asymptote_values::domain::violations::types::RepoPath("src/a.rs".into()),
                ],
                ..crate::outbound::repository::fixtures::fake::RepositoryFake::default()
            },
        ),
        ..scenario
    };
    let report = use_case(&targeted).check(CheckRequest {
        against: Against::Since(Revision("origin/main".into())),
        ..request()
    })?;
    let ran: Vec<&str> = report.runs.iter().map(|run| &*run.run.tool.0).collect();
    Ok(format!(
        "ran {}; verdict {:?}",
        ran.join("+"),
        report.verdict
    ))
}

/// Builds a scenario for testing failure tail selection across exit-status and BMF tools.
fn exit_tail_scenario(
    output: asymptote_values::domain::manifest::types::Output,
    stdout: &str,
    stderr: &str,
) -> Scenario {
    let mut manifest =
        crate::outbound::manifest::fixtures::fake::ManifestFake::of(super::fixtures::ROOT, &["ci"]);
    for tool in &mut manifest.manifest.tools {
        tool.output = output;
    }
    let mut tools =
        crate::outbound::tools::fixtures::fake::ToolsFake::default().answering("ci", 1, stdout);
    for answer in tools.answers.values_mut() {
        answer.stderr = crate::outbound::tools::types::Captured(stderr.into());
    }
    Scenario {
        manifest: std::sync::Arc::new(manifest),
        tools: std::sync::Arc::new(tools),
        ..scenario()
    }
}

/// Builds the fixture for a [`JunitScene`].
fn junit_initial(kind: JunitScene) -> Scenario {
    match kind {
        JunitScene::Pass => junit_scenario(0, "ok-xml", "", Some(Vec::new())),
        JunitScene::Fail => junit_scenario(
            1,
            "fail-xml",
            "",
            Some(vec![
                crate::outbound::junit::fixtures::fake::failure(
                    "pkg.auth",
                    "test_login",
                    "/repo/p/./tests\\a.py",
                    12,
                    "expected 200",
                ),
                crate::outbound::junit::fixtures::fake::failure(
                    "pkg.auth",
                    "test_dot",
                    ".",
                    5,
                    "dot path degrades to unknown",
                ),
            ]),
        ),
        JunitScene::ZeroExitWithFailure => junit_scenario(
            0,
            "fail-xml",
            "",
            Some(vec![crate::outbound::junit::fixtures::fake::failure(
                "pkg.auth",
                "test_login",
                "tests/a.py",
                12,
                "expected 200",
            )]),
        ),
        JunitScene::NonZeroCorruptFallbackStdout => {
            junit_scenario(2, "syntax error on stdout\n", "", None)
        }
        JunitScene::ZeroExitCorruptUnreadable => junit_scenario(0, "not xml", "", None),
    }
}

/// Builds a scenario with one `JUnit` tool returning `code`, `stdout`, `stderr`, and optional parsed failures.
fn junit_scenario(
    code: i32,
    stdout: &str,
    stderr: &str,
    parsed: Option<Vec<asymptote_values::domain::judgement::types::TestFailure>>,
) -> Scenario {
    let mut manifest = crate::outbound::manifest::fixtures::fake::ManifestFake::of(
        super::fixtures::ROOT,
        &["unit"],
    );
    for tool in &mut manifest.manifest.tools {
        tool.output = asymptote_values::domain::manifest::types::Output::Junit;
    }
    let mut tools = crate::outbound::tools::fixtures::fake::ToolsFake::default()
        .answering("unit", code, stdout);
    for answer in tools.answers.values_mut() {
        answer.stderr = crate::outbound::tools::types::Captured(stderr.into());
    }
    let junit = parsed.map_or_else(
        crate::outbound::junit::fixtures::fake::JunitFake::default,
        |failures| crate::outbound::junit::fixtures::fake::reading(stdout, failures),
    );
    Scenario {
        manifest: std::sync::Arc::new(manifest),
        tools: std::sync::Arc::new(tools),
        junit: std::sync::Arc::new(junit),
        ..scenario()
    }
}

/// Verifies `Output::Junit` semantics across pass, fail, fail-closed zero exit, and corrupt fallback cases.
fn junit_check(scenario: &Scenario, scene: JunitScene) -> Result<String, Failure> {
    use asymptote_values::domain::judgement::types::{Failure as RunFailure, TestLocation};
    let report = use_case(scenario).check(request())?;
    let Some(run) = report.runs.first() else {
        panic!("one junit tool run");
    };
    let operations = || scenario.lock.read().map_or(usize::MAX, |ops| ops.0.len());
    match scene {
        JunitScene::Pass => {
            let up_report = up(scenario)
                .up(up_request(Selectors::default()))
                .expect("up succeeds cleanly with nothing to write");
            assert!(
                up_report.recorded.is_empty() && up_report.perf.is_empty(),
                "passing junit tool writes zero lock records"
            );
            Ok(format!("{:?}; lock {}", report.verdict, operations()))
        }
        JunitScene::Fail => {
            let Status::Failed(RunFailure::TestsFailed { failures }) = &run.run.status else {
                panic!("expected TestsFailed");
            };
            let place = match failures.first().map(|item| &item.location) {
                Some(TestLocation::Line(path, line)) => format!("{}:{}", path.0, line.0),
                other => format!("{other:?}"),
            };
            assert!(
                matches!(
                    failures.get(1).map(|item| &item.location),
                    Some(TestLocation::Unknown)
                ),
                "empty normalized path degrades to TestLocation::Unknown"
            );
            let up_word = match up(scenario).up(up_request(Selectors::default())) {
                Err(crate::inbound::use_cases::up::errors::UpError::ToolsFailed { .. }) => {
                    "up refused"
                }
                other => panic!("expected ToolsFailed from up, got {other:?}"),
            };
            Ok(format!(
                "{:?}; {place}; {up_word}; lock {}",
                report.verdict,
                operations()
            ))
        }
        JunitScene::ZeroExitWithFailure => {
            let Status::Failed(RunFailure::TestsFailed { failures }) = &run.run.status else {
                panic!("expected fail-closed TestsFailed");
            };
            Ok(format!("{:?}; {} failure", report.verdict, failures.len()))
        }
        JunitScene::NonZeroCorruptFallbackStdout => {
            let Status::Failed(RunFailure::Exited { code, stderr }) = &run.run.status else {
                panic!("expected Exited fallback");
            };
            Ok(format!("Exited {}: {}", code.0, stderr.0))
        }
        JunitScene::ZeroExitCorruptUnreadable => {
            let Status::Failed(RunFailure::Unreadable { .. }) = &run.run.status else {
                panic!("expected Unreadable on zero exit with corrupt XML");
            };
            Ok("Unreadable".to_owned())
        }
    }
}

/// Checks the failure tail surfaced for exit-status and BMF non-zero exits, while verifying full streams stay intact.
fn exit_tail_check(scenario: &Scenario, scene: Scene) -> Result<String, Failure> {
    let report = use_case(scenario).check(request())?;
    let Some(run) = report.runs.first() else {
        panic!("one failed tool");
    };
    let Status::Failed(asymptote_values::domain::judgement::types::Failure::Exited {
        stderr: displayed,
        ..
    }) = &run.run.status
    else {
        panic!("exit failure");
    };
    let asymptote_values::domain::reports::types::FailureOutput::Captured {
        stdout, stderr, ..
    } = &run.failure_output
    else {
        panic!("captured failure output");
    };
    let summary = if matches!(scene, Scene::ExitStatusEmptyStderrUsesStdoutTail) {
        assert!(
            stderr.0.is_empty(),
            "captured stderr remains empty even when display tail falls back to stdout"
        );
        assert!(
            stdout.0.contains("line 1\n"),
            "captured stdout retains the complete untruncated stream"
        );
        let count = displayed.0.lines().count();
        let first = displayed.0.lines().next().unwrap_or_default();
        let last = displayed.0.lines().last().unwrap_or_default();
        format!("tail {count} lines; starts {first}; ends {last}")
    } else if displayed.0.is_empty() {
        "empty".to_owned()
    } else {
        displayed.0.to_string()
    };
    Ok(summary)
}

fn told(scene: Input) -> Result<String, Failure> {
    let scenario = initial(scene);
    match scene {
        Scene::DualFailure => {
            scenario.lock.append(&Operation {
                parents: vec![asymptote_values::domain::operations::types::OperationId(
                    "missing-parent".into(),
                )],
                covers: Vec::new(),
                accepted: Vec::new(),
                removed: Vec::new(),
                perf: Vec::new(),
                perf_removed: Vec::new(),
            })?;
            said(&scenario, request())
        }
        Scene::StdoutFailure | Scene::LongStderrFailure => captured_failure(&scenario, scene),
        Scene::ExitStatusBothStreams
        | Scene::ExitStatusEmptyStderrUsesStdoutTail
        | Scene::ExitStatusWhitespaceStderrUsesStdout
        | Scene::ExitStatusBothEmpty
        | Scene::BmfExitDoesNotDumpStdout => exit_tail_check(&scenario, scene),
        Scene::FixEmptyStderrUsesStdout => {
            let report = use_case(&scenario).check(CheckRequest {
                fixing: Fixing::Fix,
                ..request()
            })?;
            let Some(failed) = report.failed_fixes.first() else {
                panic!("one failed fix");
            };
            let asymptote_values::domain::judgement::types::Failure::Exited { stderr, .. } =
                &failed.failure
            else {
                panic!("fix exited failure");
            };
            Ok(stderr.0.to_string())
        }
        Scene::Junit(kind) => junit_check(&scenario, kind),
        Scene::First | Scene::Unreadable => said(&scenario, request()),
        Scene::ImprovedPlain | Scene::ImprovedFixing | Scene::ImprovedSince => improved(
            if matches!(scene, Scene::ImprovedFixing) {
                Fixing::Fix
            } else {
                Fixing::Report
            },
            if matches!(scene, Scene::ImprovedSince) {
                Against::Since(Revision("origin/main".into()))
            } else {
                Against::Lock
            },
            &scenario,
        ),
        Scene::HigherIsBetterRegressedUp => higher_is_better_regressed_up(&scenario),
        Scene::HigherIsBetterImproved => higher_is_better_improved(&scenario),
        Scene::ToolScoped => tool_scoped_check(),
        Scene::PlanSelection => plan_selection_check(),
        Scene::ImprovedDryRun => improved_dry_run(&scenario),
        Scene::ParallelBatchForwarding => parallel_batch_forwarding_check(),
        Scene::ParallelSubprocessDeterminism => parallel_subprocess_determinism_check(),
        Scene::Warm => warm_as_cold(&scenario),
        Scene::RangeKept => {
            warm(&scenario)?;
            said(&scenario, request())
        }
        Scene::RangeMoved => {
            warm(&scenario)?;
            said(&after_a_commit(scenario), request())
        }
        Scene::Unread => unread(&scenario),
        Scene::OneInputEdited => one_input_edited(&scenario),
        Scene::SaveRefused => save_refused(scenario),
        Scene::FailedAfterWarm => failed_after_warm(scenario),
        Scene::FailureBesideSuccess => failure_beside_success(scenario),
        Scene::ManyRuns => many_runs(&scenario),
        Scene::Edited => {
            warm(&scenario)?;
            scenario
                .sources
                .write("src/a.rs", "fn a() {}\nfn b() {}\n// more\n");
            said(&scenario, request())
        }
        Scene::Accepted | Scene::SinceAccepted => {
            let first = use_case(&scenario).check(request())?;
            let lock = std::sync::Arc::clone(&scenario.lock);
            let made = accepting(
                &[],
                &first.outcome.new,
                &Provenance::Unknown,
                &Day("2026-10-19".into()),
                Some(&Reason("why".into())),
                &|key| lock.id(key),
            );
            let operation = Operation {
                parents: Vec::new(),
                covers: Vec::new(),
                accepted: made.records,
                removed: Vec::new(),
                perf: Vec::new(),
                perf_removed: Vec::new(),
            };
            // The accepting operation's id is not needed: the check reads the lock back through the same fake.
            lock.append(&operation)?;
            let asked = if matches!(scene, Scene::SinceAccepted) {
                CheckRequest {
                    against: Against::Since(Revision("origin/main".into())),
                    ..request()
                }
            } else {
                request()
            };
            said(&scenario, asked)
        }
        Scene::SinceResolvedStale | Scene::SinceResolvedDrained => {
            let first = use_case(&scenario).check(request())?;
            let accepted = up(&scenario)
                .up(up_request(Selectors::default()))
                .expect("up accepts the findings");
            assert_eq!(accepted.recorded.len(), 2, "both findings recorded");
            assert_eq!(first.outcome.new.len(), 2, "two findings reported");
            let clean = with_sarif(scenario, reading(LOG, Vec::new()));
            let diff_request = CheckRequest {
                against: Against::Since(Revision("origin/main".into())),
                ..request()
            };
            if matches!(scene, Scene::SinceResolvedStale) {
                said(&clean, diff_request)
            } else {
                let stale = use_case(&clean).check(diff_request.clone())?;
                assert_eq!(stale.outcome.resolved.len(), 2, "both findings resolved");
                let drained = down(&clean)
                    .down(down_request())
                    .expect("down drains the resolved findings");
                assert_eq!(drained.dropped.len(), 2, "both findings drained");
                said(&clean, diff_request)
            }
        }
        Scene::SinceLockOnly => since_lock_only(scenario),
        Scene::Since | Scene::Detached => said(
            &scenario,
            CheckRequest {
                against: Against::Since(Revision("origin/main".into())),
                ..request()
            },
        ),
        Scene::Nowhere => said(
            &scenario,
            CheckRequest {
                start: ProductRoot("/elsewhere".into()),
                ..request()
            },
        ),
    }
}

/// A product with a `higher-is-better` BMF tool `bench` (`tolerance-percent = { line-percent = 5 }`), seeded at 80.0.
fn higher_is_better_scenario(measured_value: f64) -> Scenario {
    use asymptote_values::domain::manifest::types::{
        Argument, Argv, Direction, Fix, Group, Output, Percent, Seconds, Tool,
    };
    use asymptote_values::domain::operations::types::MeasureName;
    use asymptote_values::domain::violations::types::ToolId;
    use std::collections::BTreeMap;
    let mut fake = crate::outbound::manifest::fixtures::fake::ManifestFake::of(
        super::fixtures::ROOT,
        &["lint"],
    );
    fake.manifest.tools.push(Tool {
        target: Target::Always,
        id: ToolId("bench".into()),
        run: Argv(vec![Argument("bench".into())]),
        fix: Fix::Absent,
        output: Output::Bmf,
        groups: vec![Group("perf".into())],
        timeout: Seconds(60),
        tolerance: BTreeMap::from([(MeasureName("line-percent".into()), Percent(5))]),
        direction: BTreeMap::from([(
            MeasureName("line-percent".into()),
            Direction::HigherIsBetter,
        )]),
        isolation: asymptote_values::domain::manifest::types::Isolation::Shared,
    });
    let base = Scenario {
        manifest: std::sync::Arc::new(fake),
        tools: std::sync::Arc::new(
            crate::outbound::tools::fixtures::fake::ToolsFake::default()
                .answering("lint", 0, LOG)
                .answering("bench", 0, "bench-log"),
        ),
        sarif: std::sync::Arc::new(reading(LOG, Vec::new())),
        bmf: std::sync::Arc::new(crate::outbound::bmf::fixtures::fake::reading(
            "bench-log",
            vec![crate::outbound::bmf::fixtures::fake::measurement(
                "c",
                "line-percent",
                measured_value,
            )],
        )),
        ..scenario()
    };
    base.lock
        .append(&Operation {
            parents: Vec::new(),
            covers: Vec::new(),
            accepted: Vec::new(),
            removed: Vec::new(),
            perf: vec![super::fixtures::perf_record("line-percent", 80.0)],
            perf_removed: Vec::new(),
        })
        .expect("seed lock");
    base
}

/// Verifies `check` fails on a `higher-is-better` regression, `up --tool bench` accepts the lower median, and the next `check` passes.
fn higher_is_better_regressed_up(scenario: &Scenario) -> Result<String, Failure> {
    use asymptote_values::domain::violations::types::ToolId;
    let first = use_case(scenario).check(request())?;
    let direction = first.perf.regressed[0].direction;
    let accepted = up(scenario)
        .up(up_request(Selectors {
            tools: vec![ToolId("bench".into())],
            ..Selectors::default()
        }))
        .expect("up accepts the regressed higher-is-better median");
    let after = use_case(scenario).check(request())?;
    Ok(format!(
        "{:?} regressed {} {:?}; up {} best {}; then {:?}",
        first.verdict,
        first.perf.regressed.len(),
        direction,
        accepted.perf.len(),
        accepted.perf[0].best.0,
        after.verdict
    ))
}

/// Verifies `check` passes on a `higher-is-better` improvement and rewrites the lock upward.
fn higher_is_better_improved(scenario: &Scenario) -> Result<String, Failure> {
    let report = use_case(scenario).check(request())?;
    let direction = report.perf.improved[0].direction;
    let folded = asymptote_values::domain::operations::service::fold(&scenario.lock.held())?;
    Ok(format!(
        "{:?} improved {} {:?}; best {}; operations {}",
        report.verdict,
        report.perf.improved.len(),
        direction,
        folded.perf[0].best.0,
        scenario.lock.held().len()
    ))
}

/// Verifies `Writing::DryRun` withholds perf lock rewrites on improvement.
fn improved_dry_run(scenario: &Scenario) -> Result<String, Failure> {
    let report = use_case(scenario).check(CheckRequest {
        writing: crate::domain::ratchet::types::Writing::DryRun,
        ..request()
    })?;
    Ok(format!(
        "{:?} improved {} {:?}; operations {}",
        report.verdict,
        report.perf.improved.len(),
        report.perf.rewriting,
        scenario.lock.held().len()
    ))
}

/// Verifies `--tool` runs and judges only named tools (single, multiple, and combined with `--groups`).
fn tool_scoped_check() -> Result<String, Failure> {
    use asymptote_values::domain::manifest::types::{Group, Groups};
    use asymptote_values::domain::violations::types::ToolId;
    let mut fake = crate::outbound::manifest::fixtures::fake::ManifestFake::of(
        super::fixtures::ROOT,
        &["lint", "style", "bench"],
    );
    if let Some(bench) = fake.manifest.tools.get_mut(2) {
        bench.groups = vec![Group("perf".into())];
    }
    let base = Scenario {
        manifest: std::sync::Arc::new(fake),
        tools: std::sync::Arc::new(
            crate::outbound::tools::fixtures::fake::ToolsFake::default()
                .answering("lint", 0, LOG)
                .answering("style", 0, LOG)
                .answering("bench", 0, LOG),
        ),
        sarif: std::sync::Arc::new(reading(
            LOG,
            vec![crate::outbound::sarif::fixtures::fake::result(
                "src/a.rs", 1,
            )],
        )),
        ..scenario()
    };
    let _first = use_case(&base).check(request())?;
    let _accepted = up(&base)
        .up(up_request(Selectors::default()))
        .expect("accept all findings");
    // Now all three tools report clean (resolved); judging unselected tools would report extra resolved records.
    let clean = Scenario {
        sarif: std::sync::Arc::new(reading(LOG, Vec::new())),
        ..base
    };
    let single = use_case(&clean).check(CheckRequest {
        tools: vec![ToolId("lint".into())],
        ..request()
    })?;
    let single_ran: Vec<&str> = single.runs.iter().map(|run| &*run.run.tool.0).collect();
    let pair = use_case(&clean).check(CheckRequest {
        tools: vec![ToolId("lint".into()), ToolId("style".into())],
        ..request()
    })?;
    let pair_ran: Vec<&str> = pair.runs.iter().map(|run| &*run.run.tool.0).collect();
    let empty = use_case(&clean).check(CheckRequest {
        groups: Groups::Only(vec![Group("lint".into())]),
        tools: vec![ToolId("bench".into())],
        ..request()
    })?;
    Ok(format!(
        "single: {} ({} resolved, {} stale); pair: {} ({} resolved); empty-intersection: {} runs",
        single_ran.join("+"),
        single.outcome.resolved.len(),
        single.outcome.stale.len(),
        pair_ran.join("+"),
        pair.outcome.resolved.len(),
        empty.runs.len()
    ))
}

/// Verifies `CheckMode::Plan` resolves `RUN`/`SKIP` reasons without executing any tools or writing any locks.
fn plan_selection_check() -> Result<String, Failure> {
    use super::types::{CheckMode, PlanDecision, RunReason, SkipReason};
    use asymptote_values::domain::manifest::types::{
        Argument, Argv, Fix, Group, Groups, Manifest, Output, Pin, Seconds, Tool,
    };
    use asymptote_values::domain::violations::types::{RepoPath, ToolId};
    let make = |id: &str, group: &str, target: Target| Tool {
        id: ToolId(id.into()),
        run: Argv(vec![Argument(id.into())]),
        fix: Fix::Absent,
        groups: vec![Group(group.into())],
        output: Output::Sarif,
        timeout: Seconds(60),
        target,
        tolerance: std::collections::BTreeMap::new(),
        direction: std::collections::BTreeMap::new(),
        isolation: asymptote_values::domain::manifest::types::Isolation::Shared,
    };
    let manifest = crate::outbound::manifest::fixtures::fake::ManifestFake {
        root: ProductRoot(super::fixtures::ROOT.into()),
        manifest: Manifest {
            asymptote: Pin::Unpinned,
            jobs: asymptote_values::domain::manifest::types::JobLimit::Serial,
            tools: vec![
                make("clippy", "lint", Target::Always),
                make(
                    "affected",
                    "lint",
                    Target::Glob(Pathspec("crates/a/**".into())),
                ),
                make("e2e", "lint", Target::Glob(Pathspec("e2e/**".into()))),
                make("memory", "perf", Target::Glob(Pathspec("mem/**".into()))),
            ],
            members: Vec::new(),
            hooks: Vec::new(),
        },
        written: std::sync::Mutex::default(),
    };
    let mut changed_target_paths = std::collections::BTreeMap::new();
    let _inserted = changed_target_paths.insert(
        Pathspec("crates/a/**".into()),
        RepoPath("crates/a/src/lib.rs".into()),
    );
    let repository = crate::outbound::repository::fixtures::fake::RepositoryFake {
        changed_target_paths,
        ..crate::outbound::repository::fixtures::fake::RepositoryFake::default()
    };
    let product = Scenario {
        manifest: std::sync::Arc::new(manifest),
        repository: std::sync::Arc::new(repository),
        ..scenario()
    };
    let format_entries = |entries: &[super::types::PlannedTool]| {
        entries
            .iter()
            .map(|entry| {
                let tag = match &entry.decision {
                    PlanDecision::Run(RunReason::Untargeted) => "untargeted".to_owned(),
                    PlanDecision::Run(RunReason::FullCheck) => "full".to_owned(),
                    PlanDecision::Run(RunReason::MatchedPath(path)) => {
                        format!("matched:{}", path.0)
                    }
                    PlanDecision::Run(RunReason::LockChanged) => "lock".to_owned(),
                    PlanDecision::Skip(SkipReason::OutsideGroups) => "out-groups".to_owned(),
                    PlanDecision::Skip(SkipReason::OutsideTools) => "out-tools".to_owned(),
                    PlanDecision::Skip(SkipReason::OutsideGroupsAndTools) => "out-both".to_owned(),
                    PlanDecision::Skip(SkipReason::NoMatchedFiles) => "no-match".to_owned(),
                    PlanDecision::Skip(SkipReason::Untargeted) => "skip-untargeted".to_owned(),
                };
                format!("{}={tag}", entry.tool.0)
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    let diff_plan = use_case(&product).check(CheckRequest {
        against: Against::Since(Revision("origin/main".into())),
        groups: Groups::Only(vec![Group("lint".into())]),
        mode: CheckMode::Plan,
        ..request()
    })?;
    let intersected = use_case(&product).check(CheckRequest {
        against: Against::Since(Revision("origin/main".into())),
        groups: Groups::Only(vec![Group("lint".into())]),
        tools: vec![ToolId("affected".into())],
        mode: CheckMode::Plan,
        ..request()
    })?;
    Ok(format!(
        "diff: {}; intersected: {}; ran {}; locks {}; saves {}",
        format_entries(&diff_plan.planned),
        format_entries(&intersected.planned),
        product.tools.ran().len(),
        product.lock.held().len(),
        product
            .store
            .saves
            .load(std::sync::atomic::Ordering::Relaxed)
    ))
}

fn subject(input: Input) -> Result<Value, Failure> {
    told(input).map(std::borrow::Cow::Owned)
}

/// Records every [`Batch`] forwarded by `CheckUseCaseImpl::check`.
#[derive(Debug, Default)]
struct BatchProbeFake {
    /// Captured batches in invocation order.
    batches: std::sync::Mutex<Vec<crate::outbound::tools::types::Batch>>,
}

impl crate::outbound::tools::interface::ToolsPort for BatchProbeFake {
    fn run(
        &self,
        _invocation: &crate::outbound::tools::types::Invocation,
    ) -> crate::outbound::tools::types::Completion {
        crate::outbound::tools::types::Completion {
            ending: crate::outbound::tools::types::Ending::Exited(
                crate::outbound::tools::types::ExitCode(0),
            ),
            stdout: crate::outbound::tools::types::Captured(LOG.into()),
            stderr: crate::outbound::tools::types::Captured::default(),
        }
    }

    fn run_batch(
        &self,
        batch: &crate::outbound::tools::types::Batch,
    ) -> crate::outbound::tools::types::Completions {
        self.batches
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(batch.clone());
        crate::outbound::tools::types::Completions(
            batch
                .invocations
                .iter()
                .map(|item| self.run(&item.invocation))
                .collect(),
        )
    }
}

/// Builds a minimal SARIF tool in group `lint` with the given `isolation`.
fn isolated_tool(
    id: &str,
    isolation: asymptote_values::domain::manifest::types::Isolation,
) -> asymptote_values::domain::manifest::types::Tool {
    use asymptote_values::domain::manifest::types::{
        Argument, Argv, Fix, Group, Output, Seconds, Tool,
    };
    use asymptote_values::domain::violations::types::ToolId;
    Tool {
        id: ToolId(id.into()),
        target: Target::Always,
        run: Argv(vec![Argument(id.into())]),
        fix: Fix::Absent,
        output: Output::Sarif,
        groups: vec![Group("lint".into())],
        timeout: Seconds(60),
        tolerance: std::collections::BTreeMap::new(),
        direction: std::collections::BTreeMap::new(),
        isolation,
    }
}

/// Verifies `CheckUseCaseImpl::check` resolves manifest/request `jobs` and forwards per-tool isolation into `Batch`.
fn parallel_batch_forwarding_check() -> Result<String, Failure> {
    use super::types::Concurrency;
    use asymptote_values::domain::manifest::types::{
        Isolation, JobLimit, Jobs, LockName, Manifest, Pin,
    };
    let run_case = |manifest_jobs: JobLimit,
                    requested: Concurrency|
     -> Result<crate::outbound::tools::types::Batch, Failure> {
        let base = scenario();
        let probe = std::sync::Arc::new(BatchProbeFake::default());
        let manifest =
            std::sync::Arc::new(crate::outbound::manifest::fixtures::fake::ManifestFake {
                root: ProductRoot(super::fixtures::ROOT.into()),
                manifest: Manifest {
                    asymptote: Pin::Unpinned,
                    jobs: manifest_jobs,
                    tools: vec![
                        isolated_tool("a", Isolation::Shared),
                        isolated_tool("b", Isolation::Locked(LockName("cargo".into()))),
                        isolated_tool("c", Isolation::Exclusive),
                    ],
                    members: Vec::new(),
                    hooks: Vec::new(),
                },
                written: std::sync::Mutex::default(),
            });
        let check = super::use_case::CheckUseCaseImpl::new(super::types::CheckPorts {
            manifest,
            accepted: crate::application::accepted_state::service::AcceptedState::new(
                std::sync::Arc::<crate::outbound::lock::fixtures::fake::LockFake>::clone(
                    &base.lock,
                ),
                std::sync::Arc::<
                    crate::outbound::repository::fixtures::fake::RepositoryFake,
                >::clone(&base.repository),
            ),
            tools: std::sync::Arc::<BatchProbeFake>::clone(&probe),
            sarif: std::sync::Arc::new(reading(LOG, Vec::new())),
            bmf: std::sync::Arc::<crate::outbound::bmf::fixtures::fake::BmfFake>::clone(&base.bmf),
            junit: std::sync::Arc::<crate::outbound::junit::fixtures::fake::JunitFake>::clone(
                &base.junit,
            ),
            lock: std::sync::Arc::<crate::outbound::lock::fixtures::fake::LockFake>::clone(
                &base.lock,
            ),
            sources: std::sync::Arc::<crate::outbound::sources::fixtures::fake::SourcesFake>::clone(
                &base.sources,
            ),
            digest: std::sync::Arc::<crate::outbound::digest::fixtures::fake::DigestFake>::clone(
                &base.digest,
            ),
            store: std::sync::Arc::<
                crate::outbound::check_store::fixtures::fake::CheckStoreFake,
            >::clone(&base.store),
            repository: std::sync::Arc::<
                crate::outbound::repository::fixtures::fake::RepositoryFake,
            >::clone(&base.repository),
        });
        let _report = check.check(CheckRequest {
            jobs: requested,
            ..request()
        })?;
        Ok(probe
            .batches
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(0))
    };
    let default_batch = run_case(JobLimit::Serial, Concurrency::Manifest)?;
    let manifest_batch = run_case(JobLimit::Bounded(Jobs(4)), Concurrency::Manifest)?;
    let override_serial = run_case(JobLimit::Bounded(Jobs(4)), Concurrency::Override(Jobs(1)))?;
    let override_parallel = run_case(JobLimit::Serial, Concurrency::Override(Jobs(3)))?;
    let isolations: Vec<String> = manifest_batch
        .invocations
        .iter()
        .map(|item| match &item.isolation {
            Isolation::Shared => "Shared".to_owned(),
            Isolation::Locked(name) => format!("Locked({})", name.0),
            Isolation::Exclusive => "Exclusive".to_owned(),
        })
        .collect();
    Ok(format!(
        "default {}; manifest {}; override-serial {}; override-parallel {}; isolations {}",
        default_batch.jobs.0,
        manifest_batch.jobs.0,
        override_serial.jobs.0,
        override_parallel.jobs.0,
        isolations.join(",")
    ))
}

/// Builds a shell SARIF tool for subprocess determinism tests.
fn shell_sarif_tool(
    id: &str,
    script: &str,
    isolation: asymptote_values::domain::manifest::types::Isolation,
) -> asymptote_values::domain::manifest::types::Tool {
    use asymptote_values::domain::manifest::types::{
        Argument, Argv, Fix, Group, Output, Seconds, Tool,
    };
    use asymptote_values::domain::violations::types::ToolId;
    Tool {
        id: ToolId(id.into()),
        target: Target::Always,
        run: Argv(
            ["sh", "-c", script]
                .into_iter()
                .map(|word| Argument(word.into()))
                .collect(),
        ),
        fix: Fix::Absent,
        output: Output::Sarif,
        groups: vec![Group("lint".into())],
        timeout: Seconds(30),
        tolerance: std::collections::BTreeMap::new(),
        direction: std::collections::BTreeMap::new(),
        isolation,
    }
}

/// Verifies real concurrent subprocess execution through `CheckUseCaseImpl` matches serial reports identically.
fn parallel_subprocess_determinism_check() -> Result<String, Failure> {
    use super::types::Concurrency;
    use asymptote_values::domain::manifest::types::{
        Isolation, JobLimit, Jobs, LockName, Manifest, Pin,
    };
    let sarif_of = |rule: &str, line: u32| {
        format!(
            r#"printf '{{"version":"2.1.0","runs":[{{"tool":{{"driver":{{"name":"t"}}}},"results":[{{"ruleId":"{rule}","level":"warning","message":{{"text":"m"}},"locations":[{{"physicalLocation":{{"artifactLocation":{{"uri":"src/a.rs"}},"region":{{"startLine":{line}}}}}}}]}}]}}]}}'"#
        )
    };
    let tempdir = tempfile::tempdir().expect("tempdir for real subprocess check");
    let root = ProductRoot(tempdir.path().display().to_string().into());
    let run_check = |requested: Concurrency| -> Result<super::types::CheckReport, Failure> {
        let base = scenario();
        let manifest =
            std::sync::Arc::new(crate::outbound::manifest::fixtures::fake::ManifestFake {
                root: root.clone(),
                manifest: Manifest {
                    asymptote: Pin::Unpinned,
                    jobs: JobLimit::Bounded(Jobs(3)),
                    tools: vec![
                        shell_sarif_tool(
                            "slow",
                            &format!("sleep 0.15; {}", sarif_of("r-slow", 2)),
                            Isolation::Locked(LockName("cargo".into())),
                        ),
                        shell_sarif_tool("fast", &sarif_of("r-fast", 1), Isolation::Shared),
                        shell_sarif_tool(
                            "mid",
                            &sarif_of("r-mid", 1),
                            Isolation::Locked(LockName("cargo".into())),
                        ),
                    ],
                    members: Vec::new(),
                    hooks: Vec::new(),
                },
                written: std::sync::Mutex::default(),
            });
        let check = super::use_case::CheckUseCaseImpl::new(super::types::CheckPorts {
            manifest,
            accepted: crate::application::accepted_state::service::AcceptedState::new(
                std::sync::Arc::<crate::outbound::lock::fixtures::fake::LockFake>::clone(
                    &base.lock,
                ),
                std::sync::Arc::<
                    crate::outbound::repository::fixtures::fake::RepositoryFake,
                >::clone(&base.repository),
            ),
            tools: std::sync::Arc::new(crate::outbound::tools::factory::subprocess(
                crate::outbound::tools::factory::ToolsConnection::new(),
            )),
            sarif: std::sync::Arc::new(crate::outbound::sarif::factory::serde_sarif()),
            bmf: std::sync::Arc::<crate::outbound::bmf::fixtures::fake::BmfFake>::clone(&base.bmf),
            junit: std::sync::Arc::<crate::outbound::junit::fixtures::fake::JunitFake>::clone(
                &base.junit,
            ),
            lock: std::sync::Arc::<crate::outbound::lock::fixtures::fake::LockFake>::clone(
                &base.lock,
            ),
            sources: std::sync::Arc::<crate::outbound::sources::fixtures::fake::SourcesFake>::clone(
                &base.sources,
            ),
            digest: std::sync::Arc::<crate::outbound::digest::fixtures::fake::DigestFake>::clone(
                &base.digest,
            ),
            store: std::sync::Arc::<
                crate::outbound::check_store::fixtures::fake::CheckStoreFake,
            >::clone(&base.store),
            repository: std::sync::Arc::<
                crate::outbound::repository::fixtures::fake::RepositoryFake,
            >::clone(&base.repository),
        });
        check.check(CheckRequest {
            start: root.clone(),
            jobs: requested,
            ..request()
        })
    };
    let parallel_report = run_check(Concurrency::Manifest)?;
    let serial_report = run_check(Concurrency::Override(Jobs(1)))?;
    let order: Vec<&str> = parallel_report
        .runs
        .iter()
        .map(|run| &*run.run.tool.0)
        .collect();
    let equal = parallel_report == serial_report;
    Ok(format!(
        "order {}; equal-to-serial {equal}; lock-order preserved",
        order.join(",")
    ))
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    run(CASES, Word::Refuses, subject);
}

#[test]
fn fails() {
    run(CASES, Word::Fails, subject);
}
