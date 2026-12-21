// tastemaker-ignore[idiomatic.arch/file-length]: the use-case spec places one use_case_test.rs per use case and no second one: its case table proves every promise of check over the fakes, the store's lifecycle among them (unchanged inputs still run each command, fresh checks observe edits, a refused write keeps the store), and the rows share one scenario and one runner.
//! What the `check` use case promises, against the fakes of the ports it calls.

use super::errors::CheckError;
use super::fixtures::{
    LOG, Scenario, after_a_commit, down, down_request, improved, improving, reading_a_range,
    request, scenario, two_tools, up, up_request, use_case, with_sarif,
};
use super::interface::CheckUseCase as _;
use super::types::{Against, CheckRequest, Fixing, Reuse};
use crate::cases::{Case, CaseName, Expect, Seed, Selection, Word, run};
use crate::domain::ratchet::service::accepting;
use crate::inbound::use_cases::down::interface::DownUseCase as _;
use crate::inbound::use_cases::up::errors::UpError;
use crate::inbound::use_cases::up::interface::UpUseCase as _;
use crate::outbound::bmf::factory as bmf;
use crate::outbound::bmf::fixtures::fake as metrics;
use crate::outbound::check_store::factory as stores;
use crate::outbound::check_store::fixtures::fake::kept_beneath;
use crate::outbound::check_store::interface::CheckStorePort as _;
use crate::outbound::check_store::types::KeptReport;
use crate::outbound::junit::fixtures::fake as tests;
use crate::outbound::lock::errors::LockError;
use crate::outbound::lock::factory as locks;
use crate::outbound::lock::interface::LockPort as _;
use crate::outbound::manifest::fixtures::fake as manifests;
use crate::outbound::sarif::fixtures::fake;
use crate::outbound::sarif::fixtures::fake::{SarifFake, reading};
use crate::outbound::tools::fixtures::fake as commands;
use asymptote_values::domain::judgement::types::Status;
use asymptote_values::domain::judgement::types::{Failure as ToolFailure, Verdict};
use asymptote_values::domain::manifest::types as manifest;
use asymptote_values::domain::manifest::types::{Pathspec, ProductRoot, Target};
use asymptote_values::domain::operations::errors::OperationsError;
use asymptote_values::domain::operations::service::fold;
use asymptote_values::domain::operations::types::Number;
use asymptote_values::domain::operations::types::{Day, Operation, Provenance, Reason, Revision};
use asymptote_values::domain::perf::types::Spread;
use asymptote_values::domain::reports::service::failures;
use asymptote_values::domain::selection::types::Selectors;
use asymptote_values::domain::violations::types::RuleId;
use std::fs;
use std::path::Path;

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
    FailedPublication,
    ExtremeMetrics,
    DiskSchedule,
    SeededMetrics,
    SeededFindings,
    SeededFailures,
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
        name: CaseName(
            "failed_publication_on_unchanged_inputs_cannot_authorize_the_older_regression",
        ),
        word: Word::Succeeds,
        input: || Scene::FailedPublication,
        expect: Expect::Value(std::borrow::Cow::Borrowed("accepted 110 after retry")),
    },
    Case {
        name: CaseName("finite_extremes_round_trip_and_nonfinite_samples_cannot_poison_the_lock"),
        word: Word::Succeeds,
        input: || Scene::ExtremeMetrics,
        expect: Expect::Value(std::borrow::Cow::Borrowed("two directions")),
    },
    Case {
        name: CaseName("seeded_disk_faults_and_interleavings_replay_without_losing_a_finding"),
        word: Word::Succeeds,
        input: || Scene::DiskSchedule,
        expect: Expect::Value(std::borrow::Cow::Borrowed("24 schedules")),
    },
    Case {
        name: CaseName("seeded_bmf_ratchets_tighten_and_only_up_accepts_a_regression"),
        word: Word::Succeeds,
        input: || Scene::SeededMetrics,
        expect: Expect::Value(std::borrow::Cow::Borrowed("512 seeds")),
    },
    Case {
        name: CaseName("seeded_finding_sets_tighten_independently_of_order"),
        word: Word::Succeeds,
        input: || Scene::SeededFindings,
        expect: Expect::Value(std::borrow::Cow::Borrowed("512 seeds")),
    },
    Case {
        name: CaseName("seeded_junit_and_exit_failures_are_never_accepted"),
        word: Word::Succeeds,
        input: || Scene::SeededFailures,
        expect: Expect::Value(std::borrow::Cow::Borrowed("512 seeds")),
    },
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
        name: CaseName("a_check_whose_store_cannot_be_saved_reports_the_failure"),
        word: Word::Fails,
        input: || Scene::SaveRefused,
        expect: Expect::Refusal(|error| {
            if matches!(error, CheckError::Store(_)) {
                Selection::Matches
            } else {
                Selection::Differs
            }
        }),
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

fn captured_scenario(scene: Scene) -> Scenario {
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
        Scene::StdoutFailure | Scene::LongStderrFailure => captured_scenario(scene),
        Scene::ExitStatusBothStreams => exit_tail_scenario(
            manifest::Output::ExitStatus,
            "stdout detail\n",
            "stderr error\n",
        ),
        Scene::ExitStatusEmptyStderrUsesStdoutTail => {
            let mut lines: Vec<String> = (1_usize..=29_usize)
                .map(|index| format!("line {index}"))
                .collect();
            lines.push("FAILED ci/foo_test.py:42".to_owned());
            exit_tail_scenario(manifest::Output::ExitStatus, &lines.join("\n"), "")
        }
        Scene::ExitStatusWhitespaceStderrUsesStdout => exit_tail_scenario(
            manifest::Output::ExitStatus,
            "FAILED ci/ws_test.py:9\n",
            "  \n\t \r\n ",
        ),
        Scene::ExitStatusBothEmpty => exit_tail_scenario(manifest::Output::ExitStatus, "", ""),
        Scene::BmfExitDoesNotDumpStdout => exit_tail_scenario(
            manifest::Output::Bmf,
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
        Scene::FailedPublication
        | Scene::ExtremeMetrics
        | Scene::DiskSchedule
        | Scene::SeededMetrics
        | Scene::SeededFindings
        | Scene::SeededFailures
        | Scene::First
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
    let answer = use_case(&refusing).check(request());
    assert_eq!(
        refusing.store.kept().report,
        KeptReport::Nothing,
        "no stale report"
    );
    answer.map(|report| format!("{:?}", report.verdict))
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
                Err(UpError::ToolsFailed { .. }) => "up refused",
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

fn previously_accepted(scene: Scene, scenario: &Scenario) -> Result<String, Failure> {
    let first = use_case(scenario).check(request())?;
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
    said(scenario, asked)
}

fn since_resolution(scene: Scene, scenario: Scenario) -> Result<String, Failure> {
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

fn fix_diagnostic(scenario: &Scenario) -> Result<String, Failure> {
    let report = use_case(scenario).check(CheckRequest {
        fixing: Fixing::Fix,
        ..request()
    })?;
    let failed = report.failed_fixes.first().expect("one failed fix");
    if let ToolFailure::Exited { stderr, .. } = &failed.failure {
        Ok(stderr.0.to_string())
    } else {
        Ok(format!("unexpected fix failure {:?}", failed.failure))
    }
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
        Scene::FixEmptyStderrUsesStdout => fix_diagnostic(&scenario),
        Scene::Junit(kind) => junit_check(&scenario, kind),
        Scene::FailedPublication => failed_publication(),
        Scene::ExtremeMetrics => extreme_metrics(),
        Scene::DiskSchedule => disk_schedules(),
        Scene::SeededMetrics => replay(ratchet_metrics),
        Scene::SeededFindings => replay(ratchet_findings),
        Scene::SeededFailures => replay(command_failures),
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
        Scene::Accepted | Scene::SinceAccepted => previously_accepted(scene, &scenario),
        Scene::SinceResolvedStale | Scene::SinceResolvedDrained => {
            since_resolution(scene, scenario)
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
    let folded = fold(&scenario.lock.held())?;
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
        sarif: std::sync::Arc::new(reading(LOG, vec![fake::result("src/a.rs", 1)])),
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

/// Each seed starts a fresh product. The seed alone reproduces the sequence.
fn replay(trial: fn(u64) -> Result<(), Failure>) -> Result<String, Failure> {
    let seeds = 0..512_u64;
    for seed in seeds.clone() {
        trial(seed)?;
    }
    Ok(format!("{} seeds", seeds.count()))
}

/// Supply tool stdout so the production BMF reader decodes the median and its optional bound.
fn bench_output(
    workspace: &mut Scenario,
    value: f64,
    bound: Spread,
    direction: manifest::Direction,
) {
    let mut metric = serde_json::json!({ "value": value });
    if let Spread::Given(limit) = bound {
        let field = match direction {
            manifest::Direction::LowerIsBetter => "lower_value",
            manifest::Direction::HigherIsBetter => "upper_value",
        };
        metric[field] = serde_json::json!(limit.0);
    }
    let output = serde_json::json!({ "case": { "rate": metric } });
    workspace.tools = std::sync::Arc::new(commands::ToolsFake::default().answering(
        "bench",
        0,
        &output.to_string(),
    ));
}

/// Decode the command output with the same BMF adapter as the CLI.
fn run_benchmark(workspace: &Scenario) -> Result<super::types::CheckReport, Failure> {
    super::fixtures::use_case_with(
        workspace,
        std::sync::Arc::clone(&workspace.lock),
        std::sync::Arc::clone(&workspace.store),
        std::sync::Arc::new(bmf::json()),
    )
    .check(request())
}

/// Multiples of 100 give exact integer percentage boundaries independent of `threshold()`.
fn ratchet_metrics(seed: u64) -> Result<(), Failure> {
    let mut random = Seed(seed);
    for direction in [
        manifest::Direction::LowerIsBetter,
        manifest::Direction::HigherIsBetter,
    ] {
        let lower = direction == manifest::Direction::LowerIsBetter;
        let percent = random.draw().0 % 100;
        let mut product = benchmark(direction, percent);
        let sample = |workspace: &mut Scenario, value, bound| {
            bench_output(workspace, value, bound, direction);
            run_benchmark(workspace)
        };
        let accept = |workspace: &Scenario| {
            up(workspace)
                .up(up_request(Selectors::default()))
                .expect("valid report")
                .perf
        };
        let mut units = 1000 + random.draw().0 % 100_000;
        let initial = f64::from(units * 100);
        let first = sample(&mut product, initial, Spread::Absent)?;
        assert_eq!(first.verdict, Verdict::Changed, "unseeded {seed}");
        assert_eq!(first.perf.unseeded.len(), 1, "seed {seed}");
        assert_eq!(accept(&product).len(), 1, "seed {seed}");
        let context = format!("seed {seed} {direction:?} {percent}%");
        for _round in 0..3_u32 {
            let change = 1 + random.draw().0 % 200;
            units = if lower {
                units - change
            } else {
                units + change
            };
            let best = f64::from(units * 100);
            let improved = sample(&mut product, best, Spread::Absent)?;
            assert_eq!(improved.verdict, Verdict::Pass, "{context}");
            assert_eq!(improved.perf.improved.len(), 1, "{context}");
            let tightened = product.lock.held();
            let records = fold(&tightened)?.perf;
            assert_eq!(records.len(), 1, "{context}");
            assert_eq!(
                records.first().map(|row| row.best),
                Some(Number(best)),
                "{context}"
            );
            let offset =
                |amount| f64::from(units * if lower { 100 + amount } else { 100 - amount });
            let limit = offset(percent);
            let outside = if lower {
                limit.next_up()
            } else {
                limit.next_down()
            };
            let jitter = offset(random.draw().0 % (percent + 1));
            for (value, bound) in [
                (best, Spread::Absent),
                (jitter, Spread::Absent),
                (limit, Spread::Absent),
                (outside, Spread::Given(Number(limit))),
            ] {
                let check = sample(&mut product, value, bound)?;
                assert_eq!(check.verdict, Verdict::Pass, "{context} at {value}");
                assert_eq!(check.perf.held.0, 1, "{context} at {value}");
                assert!(
                    accept(&product).is_empty(),
                    "{context} jitter changed baseline"
                );
            }
            let regression = sample(&mut product, outside, Spread::Absent)?;
            assert_eq!(
                regression.verdict,
                Verdict::Changed,
                "{context} at {outside}"
            );
            assert_eq!(regression.perf.regressed.len(), 1, "{context}");
            assert_eq!(
                regression.perf.regressed.first().map(|row| row.value),
                Some(Number(outside)),
                "{context}"
            );
            assert_eq!(
                product.lock.held(),
                tightened,
                "{context} check loosened lock"
            );
        }
        assert_eq!(accept(&product).len(), 1, "{context}");
        let accepted = product.lock.held();
        assert!(accept(&product).is_empty(), "{context} repeated up");
        assert_eq!(run_benchmark(&product)?.verdict, Verdict::Pass, "{context}");
        assert_eq!(product.lock.held(), accepted, "{context}");
    }
    Ok(())
}

fn ratchet_findings(seed: u64) -> Result<(), Failure> {
    let mut random = Seed(seed);
    let count = 2 + random.draw().0 % 12;
    let mut original: Vec<_> = (0..count)
        .map(|index| {
            let mut finding = fake::result("src/a.rs", 1);
            finding.rule = RuleId(format!("rule-{index}").into());
            finding
        })
        .collect();
    let mut product = with_sarif(scenario(), reading(LOG, original.clone()));
    let check = |workspace: &Scenario| use_case(workspace).check(request());
    let accept = |workspace: &Scenario| {
        up(workspace)
            .up(up_request(Selectors::default()))
            .expect("fresh report")
            .recorded
    };
    let first = check(&product)?;
    assert_eq!(first.verdict, Verdict::Changed, "seed {seed}");
    assert_eq!(first.outcome.new.len(), original.len(), "seed {seed}");
    assert_eq!(accept(&product).len(), original.len(), "seed {seed}");
    let baseline = product.lock.held();
    original.sort_by_cached_key(|_| random.draw().0);
    product.sarif = std::sync::Arc::new(reading(LOG, original.clone()));
    let permuted = check(&product)?;
    assert_eq!(permuted.verdict, Verdict::Pass, "seed {seed}");
    assert_eq!(permuted.outcome.accepted, first.outcome.new, "seed {seed}");
    assert!(accept(&product).is_empty(), "seed {seed} repeated up");
    let keep = usize::try_from(random.draw().0 % count).expect("small subset");
    let subset: Vec<_> = original.iter().take(keep).cloned().collect();
    product.sarif = std::sync::Arc::new(reading(LOG, subset.clone()));
    let fewer = check(&product)?;
    assert_eq!(fewer.verdict, Verdict::Changed, "seed {seed} pending down");
    assert!(fewer.outcome.new.is_empty(), "seed {seed}");
    assert_eq!(fewer.outcome.accepted.len(), keep, "seed {seed}");
    assert_eq!(
        fewer.outcome.resolved.len(),
        original.len() - keep,
        "seed {seed}"
    );
    assert_eq!(product.lock.held(), baseline, "seed {seed}");
    let drained = down(&product).down(down_request()).expect("drain subset");
    assert_eq!(drained.dropped.len(), original.len() - keep, "seed {seed}");
    assert_eq!(
        check(&product)?.verdict,
        Verdict::Pass,
        "seed {seed} after down"
    );
    let tightened = product.lock.held();
    let mut expected: Vec<_> = original
        .iter()
        .skip(keep)
        .map(|item| item.rule.clone())
        .collect();
    expected.sort();
    original.reverse();
    product.sarif = std::sync::Arc::new(reading(LOG, original));
    let restored = check(&product)?;
    assert_eq!(restored.verdict, Verdict::Changed, "seed {seed}");
    let actual: Vec<_> = restored
        .outcome
        .new
        .iter()
        .map(|item| item.rule.clone())
        .collect();
    assert_eq!(actual, expected, "seed {seed} reintroduced");
    assert_eq!(product.lock.held(), tightened, "seed {seed}");
    Ok(())
}

fn command_failures(seed: u64) -> Result<(), Failure> {
    let mut random = Seed(seed);
    let count = 2 + random.draw().0 % 8;
    let mut cases: Vec<_> = (1..=count)
        .map(|line| tests::failure("suite", &format!("test-{line}"), "src/a.rs", line, "broken"))
        .collect();
    cases.sort_by_cached_key(|_| random.draw().0);
    let mut product = scenario();
    let mut manifest = manifests::ManifestFake::of(super::fixtures::ROOT, &["unit", "status"]);
    for tool in &mut manifest.manifest.tools {
        tool.output = if &*tool.id.0 == "unit" {
            manifest::Output::Junit
        } else {
            manifest::Output::ExitStatus
        };
    }
    product.manifest = std::sync::Arc::new(manifest);
    let code = 1_i32 + i32::try_from(random.draw().0 % 125).expect("exit code");
    for (remaining, exit) in [
        (count, 0_i32),
        (1, 0_i32),
        (count, code),
        (0, code),
        (0, 0_i32),
    ] {
        cases.reverse();
        let subset: Vec<_> = cases
            .iter()
            .take(usize::try_from(remaining).expect("small count"))
            .cloned()
            .collect();
        product.junit = std::sync::Arc::new(tests::reading(LOG, subset.clone()));
        product.tools = std::sync::Arc::new(
            commands::ToolsFake::default()
                .answering("unit", 0, LOG)
                .answering("status", exit, ""),
        );
        let report = use_case(&product).check(request())?;
        let failed = usize::from(remaining > 0) + usize::from(exit != 0_i32);
        let answer = up(&product).up(up_request(Selectors::default()));
        if failed == 0 {
            assert_eq!(report.verdict, Verdict::Pass, "seed {seed}");
            assert!(
                answer.expect("recovered").recorded.is_empty(),
                "seed {seed}"
            );
        } else {
            assert_eq!(report.verdict, Verdict::Undetermined, "seed {seed}");
            assert!(
                matches!(answer, Err(UpError::ToolsFailed {count: total, ..}) if total == failed),
                "seed {seed}"
            );
        }
        if remaining > 0 {
            assert!(
                matches!(report.runs.first().map(|item| &item.run.status), Some(Status::Failed(ToolFailure::TestsFailed {failures})) if *failures == subset),
                "seed {seed}"
            );
        }
        assert!(
            product.lock.held().is_empty(),
            "seed {seed} accepted a tool failure"
        );
    }
    Ok(())
}

fn benchmark(direction: manifest::Direction, percent: u32) -> Scenario {
    let mut manifest = manifests::ManifestFake::of(super::fixtures::ROOT, &["bench"]);
    let tool = manifest.manifest.tools.first_mut().expect("benchmark");
    tool.output = manifest::Output::Bmf;
    tool.direction.extend([(
        asymptote_values::domain::operations::types::MeasureName("rate".into()),
        direction,
    )]);
    tool.tolerance.extend([(
        asymptote_values::domain::operations::types::MeasureName("rate".into()),
        manifest::Percent(percent),
    )]);
    Scenario {
        manifest: std::sync::Arc::new(manifest),
        tools: std::sync::Arc::new(commands::ToolsFake::default().answering("bench", 0, LOG)),
        ..scenario()
    }
}

/// Reopen both adapters for every operation, including retries.
fn disk_lock(root: &Path) -> impl crate::outbound::lock::interface::LockPort + use<> {
    locks::toml(ProductRoot(root.display().to_string().into()))
}

fn disk_run(root: &Path, workspace: &Scenario) -> Result<super::types::CheckReport, Failure> {
    super::fixtures::use_case_with(
        workspace,
        std::sync::Arc::new(disk_lock(root)),
        std::sync::Arc::new(stores::postcard(kept_beneath(root))),
        std::sync::Arc::new(bmf::json()),
    )
    .check(request())
}

fn disk_accept(
    root: &Path,
    workspace: &Scenario,
) -> Result<crate::inbound::use_cases::up::types::UpReport, UpError> {
    super::fixtures::up_with(
        workspace,
        std::sync::Arc::new(disk_lock(root)),
        std::sync::Arc::new(stores::postcard(kept_beneath(root))),
    )
    .up(up_request(Selectors::default()))
}

/// Only stdout changes between checks. Neither HEAD nor the source digests can detect a stale median.
fn failed_publication() -> Result<String, Failure> {
    let directory =
        tempfile::tempdir().unwrap_or_else(|error| panic!("product directory: {error}"));
    let root = directory.path();
    let direction = manifest::Direction::LowerIsBetter;
    let mut product = benchmark(direction, 0);
    bench_output(&mut product, 100.0, Spread::Absent, direction);
    assert_eq!(disk_run(root, &product)?.perf.unseeded.len(), 1, "seed");
    let seeded =
        disk_accept(root, &product).unwrap_or_else(|error| panic!("seed baseline: {error}"));
    assert_eq!(
        seeded.perf.first().map(|row| row.best),
        Some(Number(100.0)),
        "baseline"
    );
    let baseline = disk_lock(root).read()?;

    bench_output(&mut product, 150.0, Spread::Absent, direction);
    let first = disk_run(root, &product)?;
    assert_eq!(
        first.perf.regressed.first().map(|row| row.value),
        Some(Number(150.0)),
        "older regression"
    );
    let stored = stores::postcard(kept_beneath(root)).load();
    let KeptReport::Kept(report) = stored.report else {
        panic!("first check did not publish a report");
    };
    assert_eq!(
        report
            .scanned
            .iter()
            .flat_map(|scan| &scan.measurements)
            .map(|metric| metric.value)
            .collect::<Vec<_>>(),
        [Number(150.0)],
        "the earlier report really is on disk"
    );
    let diagnostics = kept_beneath(root).directory.join("check.failures.json");
    fs::remove_file(&diagnostics).unwrap_or_else(|error| panic!("clear artifact: {error}"));
    fs::create_dir_all(&diagnostics).unwrap_or_else(|error| panic!("block publication: {error}"));
    bench_output(&mut product, 110.0, Spread::Absent, direction);
    let second = disk_run(root, &product);
    assert_eq!(
        product.tools.ran().len(),
        1,
        "the check measured 110 before publication failed"
    );
    fs::remove_dir(&diagnostics).unwrap_or_else(|error| panic!("remove obstruction: {error}"));
    assert_eq!(
        disk_accept(root, &product),
        Err(UpError::NoReport),
        "stale 150"
    );
    assert!(
        matches!(second, Err(CheckError::Store(_))),
        "publication error"
    );
    assert_eq!(disk_lock(root).read()?, baseline, "no loosening");

    assert_eq!(disk_run(root, &product)?.perf.regressed.len(), 1, "retry");
    let accepted = disk_accept(root, &product).unwrap_or_else(|error| panic!("retry up: {error}"));
    let [fresh] = accepted.perf.as_slice() else {
        panic!("expected one newly accepted measurement");
    };
    Ok(format!("accepted {} after retry", fresh.best.0))
}

fn disk_schedules() -> Result<String, Failure> {
    let seeds = 0..24_u64;
    for seed in seeds.clone() {
        let first = disk_schedule(seed)?;
        assert_eq!(disk_schedule(seed)?, first, "seed {seed} changed on replay");
    }
    Ok(format!("{} schedules", seeds.count()))
}

/// Two clients read different revisions of the same product. The second check
/// replaces the first report before the first client can accept it.
fn interleave(root: &Path, seed: u64, random: &mut Seed) -> Result<Scenario, Failure> {
    let first = with_sarif(
        initial(Scene::Detached),
        reading(LOG, vec![fake::result("src/a.rs", 1)]),
    );
    let second = initial(Scene::Detached);
    second.sources.write(
        "src/a.rs",
        &format!("fn a() {{}}\nfn second_{seed}() {{}}\n"),
    );
    let (older, latest) = if random.draw().0.is_multiple_of(2) {
        (&first, &second)
    } else {
        (&second, &first)
    };
    assert_eq!(
        disk_run(root, older)?.verdict,
        Verdict::Changed,
        "seed {seed}"
    );
    assert_eq!(
        disk_run(root, latest)?.verdict,
        Verdict::Changed,
        "seed {seed}"
    );
    assert_eq!(
        disk_accept(root, older),
        Err(UpError::Moved {
            first: "src/a.rs".into(),
            count: 1
        }),
        "seed {seed} stale client"
    );
    assert!(disk_lock(root).listing()?.files.is_empty(), "seed {seed}");
    assert_eq!(disk_run(root, &first)?.outcome.new.len(), 1, "seed {seed}");
    let accepted = disk_accept(root, &first).expect("first acceptance");
    assert_eq!(accepted.recorded.len(), 1, "seed {seed}");
    assert_eq!(
        accepted.recorded.first().map(|row| &*row.since.0),
        Some("2026-10-19"),
        "seed {seed} clock"
    );
    Ok(second)
}

fn disk_schedule(seed: u64) -> Result<crate::outbound::lock::types::Operations, Failure> {
    let directory = tempfile::tempdir().expect("product");
    let root = directory.path();
    let mut random = Seed(seed);
    let workspace = interleave(root, seed, &mut random)?;
    let lock = disk_lock(root);
    let before = lock.read()?;
    let parent = before.0.keys().next().expect("one operation");
    let path = root
        .join(&*lock.directory().0)
        .join(format!("{}.lock", parent.0));
    let original = fs::read(&path).expect("original operation");
    let expected = disk_run(root, &workspace)?;
    assert_eq!(expected.verdict, Verdict::Changed, "seed {seed}");
    assert_eq!(expected.outcome.accepted.len(), 1, "seed {seed}");
    assert_eq!(expected.outcome.new.len(), 1, "seed {seed}");
    let mut schedule = [
        Fault::BitFlip,
        Fault::Truncate,
        Fault::Missing,
        Fault::Blocked,
        Fault::Diagnostics,
        Fault::TornLock,
        Fault::EditedLock,
        Fault::UnreadableLock,
    ];
    schedule.sort_by_cached_key(|_| random.draw().0);
    for fault in schedule {
        let context = format!("seed {seed} {fault:?}");
        inject(root, &workspace, &path, fault, &mut random, &context)?;
        assert_eq!(
            fs::read(&path).expect("intact operation"),
            original,
            "{context}"
        );
        assert_eq!(lock.read()?, before, "{context} changed lock");
        assert_eq!(disk_run(root, &workspace)?, expected, "{context} recovery");
        assert_eq!(disk_run(root, &workspace)?, expected, "{context} warm");
    }
    let next = disk_accept(root, &workspace).expect("recovered report");
    assert_eq!(next.recorded.len(), 1, "seed {seed}");
    let recovered = lock.read()?;
    assert_eq!(recovered.0.len(), 2, "seed {seed}");
    fs::remove_file(&path).expect("lose parent");
    assert!(
        matches!(
            disk_accept(root, &workspace),
            Err(UpError::Fold(OperationsError::MissingParent { .. }))
        ),
        "seed {seed}"
    );
    assert!(
        matches!(
            disk_run(root, &workspace),
            Err(CheckError::Fold(OperationsError::MissingParent { .. }))
        ),
        "seed {seed}"
    );
    fs::write(&path, original).expect("restore parent");
    assert_eq!(
        disk_run(root, &workspace)?.verdict,
        Verdict::Pass,
        "seed {seed}"
    );
    assert!(
        disk_accept(root, &workspace)
            .expect("repeat up")
            .recorded
            .is_empty(),
        "seed {seed}"
    );
    assert_eq!(lock.read()?, recovered, "seed {seed} repeat changed lock");
    Ok(recovered)
}

#[derive(Clone, Copy, Debug)]
enum Fault {
    BitFlip,
    Truncate,
    Missing,
    Blocked,
    Diagnostics,
    TornLock,
    EditedLock,
    UnreadableLock,
}

fn truncate(bytes: &mut Vec<u8>, random: &mut Seed) {
    let length = u32::try_from(bytes.len()).expect("small fixture");
    bytes.truncate(usize::try_from(random.draw().0 % length).expect("prefix"));
}

fn inject(
    root: &Path,
    workspace: &Scenario,
    operation: &Path,
    fault: Fault,
    random: &mut Seed,
    context: &str,
) -> Result<(), Failure> {
    let directory = kept_beneath(root).directory;
    let path = directory.join("check.store");
    let mut bytes = fs::read(&path).expect("cache");
    match fault {
        Fault::BitFlip => {
            let offset = usize::try_from(random.draw().0).expect("offset") % bytes.len();
            *bytes.get_mut(offset).expect("payload or checksum") ^= 1 << (random.draw().0 % 8);
            fs::write(&path, bytes).expect("corrupt store");
        }
        Fault::Truncate => {
            truncate(&mut bytes, random);
            fs::write(&path, bytes).expect("torn store");
        }
        Fault::Missing | Fault::Blocked => {
            fs::remove_file(&path).expect("evict");
            if matches!(fault, Fault::Blocked) {
                fs::create_dir_all(&path).expect("block read and rename");
            }
        }
        Fault::Diagnostics => {
            let json = directory.join("check.failures.json");
            let valid = fs::read(&json).expect("diagnostics");
            let mut torn = valid.clone();
            truncate(&mut torn, random);
            fs::write(&json, torn).expect("truncate diagnostics");
            assert_eq!(
                disk_run(root, workspace)?.verdict,
                Verdict::Changed,
                "{context}"
            );
            assert_eq!(
                fs::read(json).expect("rebuilt diagnostics"),
                valid,
                "{context}"
            );
            return Ok(());
        }
        Fault::TornLock | Fault::EditedLock | Fault::UnreadableLock => {
            damage_lock(root, workspace, operation, fault, random, context);
            return Ok(());
        }
    }
    for _attempt in 0..2_u32 {
        assert_eq!(
            disk_accept(root, workspace),
            Err(UpError::NoReport),
            "{context}"
        );
    }
    if matches!(fault, Fault::Blocked) {
        let before = workspace.tools.ran();
        assert!(
            matches!(disk_run(root, workspace), Err(CheckError::Store(_))),
            "{context} blocked"
        );
        assert_eq!(
            workspace.tools.ran(),
            before,
            "{context} must stop before running tools"
        );
        assert_eq!(
            disk_accept(root, workspace),
            Err(UpError::NoReport),
            "{context} failed publish"
        );
        fs::remove_dir(path).expect("unblock");
    }
    let cold = disk_run(root, workspace)?;
    assert_eq!(cold.verdict, Verdict::Changed, "{context} cold");
    assert_eq!(disk_run(root, workspace)?, cold, "{context} cold and warm");
    Ok(())
}

fn damage_lock(
    root: &Path,
    workspace: &Scenario,
    path: &Path,
    fault: Fault,
    random: &mut Seed,
    context: &str,
) {
    let original = fs::read(path).expect("operation");
    if matches!(fault, Fault::UnreadableLock) {
        fs::remove_file(path).expect("move operation");
        fs::create_dir_all(path).expect("unreadable as a file");
    } else {
        let mut bytes = original.clone();
        if matches!(fault, Fault::TornLock) {
            truncate(&mut bytes, random);
        } else {
            bytes.push(b' ');
        }
        fs::write(path, bytes).expect("damage operation");
    }
    let error = disk_lock(root).read().expect_err("damaged lock");
    if matches!(fault, Fault::UnreadableLock) {
        assert!(matches!(error, LockError::Unreadable { .. }), "{context}");
    } else {
        assert!(matches!(error, LockError::Address { .. }), "{context}");
    }
    for _retry in 0..2_u32 {
        assert_eq!(
            disk_accept(root, workspace),
            Err(UpError::Lock(error.clone())),
            "{context}"
        );
    }
    for _retry in 0..2_u32 {
        assert_eq!(
            disk_run(root, workspace),
            Err(CheckError::Lock(error.clone())),
            "{context}"
        );
        assert_eq!(
            disk_accept(root, workspace),
            Err(UpError::NoReport),
            "{context}"
        );
    }
    if matches!(fault, Fault::UnreadableLock) {
        fs::remove_dir(path).expect("clear obstruction");
    }
    fs::write(path, original).expect("restore operation");
}

/// The smallest positive subnormal and the largest finite value must survive both codecs.
/// Each regression is one representable step beyond a zero-tolerance baseline.
fn extreme_metrics() -> Result<String, Failure> {
    let tiny = f64::from_bits(1);
    for (direction, initial, improved, worse) in [
        (manifest::Direction::LowerIsBetter, f64::MAX, 0.0_f64, tiny),
        (
            manifest::Direction::HigherIsBetter,
            tiny,
            f64::MAX,
            f64::MAX.next_down(),
        ),
    ] {
        let directory = tempfile::tempdir().expect("product");
        let root = directory.path();
        let mut workspace = benchmark(direction, 0);
        let mut sample = |value: f64| {
            if value.is_finite() && value >= 0.0_f64 {
                bench_output(&mut workspace, value, Spread::Absent, direction);
                return disk_run(root, &workspace);
            }
            // Inject invalid typed values to exercise the domain guard even for non-JSON numbers.
            workspace.tools =
                std::sync::Arc::new(commands::ToolsFake::default().answering("bench", 0, LOG));
            workspace.bmf = std::sync::Arc::new(metrics::reading(
                LOG,
                vec![metrics::measurement("case", "rate", value)],
            ));
            super::fixtures::use_case_with(
                &workspace,
                std::sync::Arc::new(disk_lock(root)),
                std::sync::Arc::new(stores::postcard(kept_beneath(root))),
                std::sync::Arc::clone(&workspace.bmf),
            )
            .check(request())
        };
        assert_eq!(sample(initial)?.verdict, Verdict::Changed, "{direction:?}");
        let reader = benchmark(direction, 0);
        let seeded = disk_accept(root, &reader).expect("seed extreme");
        assert_eq!(
            seeded.perf.first().map(|row| row.best),
            Some(Number(initial)),
            "{direction:?}"
        );
        assert_eq!(sample(initial)?.verdict, Verdict::Pass, "{direction:?}");
        assert_eq!(sample(improved)?.perf.improved.len(), 1, "{direction:?}");
        let baseline = disk_lock(root).read()?;
        assert_eq!(
            fold(&baseline.0)?.perf.first().map(|row| row.best),
            Some(Number(improved)),
            "{direction:?}"
        );
        for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -tiny] {
            assert_eq!(
                sample(value)?.verdict,
                Verdict::Changed,
                "{direction:?} {value}"
            );
            assert!(
                disk_accept(root, &reader).expect("decoded").perf.is_empty(),
                "{direction:?} {value}"
            );
        }
        assert_eq!(sample(worse)?.verdict, Verdict::Changed, "{direction:?}");
        assert_eq!(
            disk_lock(root).read()?,
            baseline,
            "{direction:?} baseline poisoned"
        );
        assert_eq!(sample(improved)?.verdict, Verdict::Pass, "{direction:?}");
    }
    Ok("two directions".to_owned())
}
