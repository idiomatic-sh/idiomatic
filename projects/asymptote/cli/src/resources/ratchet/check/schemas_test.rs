// tastemaker-ignore[idiomatic.arch/file-length]: the command spec places one schemas_test.rs beside check's one schemas.rs: its case table proves each schema family that file holds (the request, the perf lines, a workspace's answer, the groups and hooks refused, the lines said on stderr), and no second test file role exists.
//! What the schemas of `check` accept and refuse, and the lines its answer prints: the request its arguments become,
//! the perf lines, and what a workspace prints.

use asymptote_core::inbound::use_cases::check::errors::CheckError;
use asymptote_core::inbound::use_cases::check::types::{
    Against, CheckReport, CheckRequest, FailedFix, Reuse, ToolRun,
};
use asymptote_values::domain::judgement::types::{
    Code, Failure as RunFailure, Inventory, Run, Status, Tail, TestClass, TestFailure,
    TestLocation, TestName, TestOutcome, Verdict,
};
use asymptote_values::domain::manifest::types::{Direction, Group, Percent, ProductRoot};
use asymptote_values::domain::operations::types::{
    BenchmarkName, Count, MeasureName, Number, PerfKey, PerfRecord, Reason,
};
use asymptote_values::domain::perf::types::{
    Improvement, PerfOutcome, Regression, Rewriting, Unseeded,
};
use asymptote_values::domain::violations::types::ToolId;

use super::super::command::CheckArguments;
use super::{PerfSchema, answered};
use crate::cases::{Case, CaseName, Expect, Word, run};
use asymptote_values::domain::manifest::types::Layout;

/// Which question is asked.
#[derive(Clone, Debug)]
enum Question {
    /// The arguments after `check`, and what request they become.
    Line(Vec<&'static str>),
    /// The arguments after `check`, under `--dry-run`.
    Previewed(Vec<&'static str>),
    /// The perf outcome of a run, printed.
    Perf(Outcomes),
    /// What a product or a workspace prints for these verdicts, at these paths.
    Printed(Layout, Vec<(&'static str, Verdict)>),
    /// A product that could not answer.
    Unanswered,
    /// The JSON's `failed_fixes`: a fix that failed when true, none when false.
    FixJson(bool),
    /// What a refused `--hook X` says when the root maps these hooks.
    Refused(&'static str),
    /// What is said on stderr, `--quiet` included, for a tool that failed and a fix that failed, in this layout.
    Said(Layout),
    /// What is said on stderr for a failing exit tool with empty vs multi-line diagnostic tail.
    SaidTail(&'static str),
    /// The arguments after `check`, held to the groups the tools declare (`lint`, `perf`).
    Known(Vec<&'static str>),
    /// The JSON of a run with a new violation an in-source ignore suppresses, a resolved record and an unjudged one.
    Judged,
    /// Full failure stdout is exposed without treating unavailable as empty.
    FailureJson,
    /// Structured `JUnit` test failure lines rendered for stderr (with and without `file:line` and body detail).
    SaidJunit,
    /// JSON representation of a failing `JUnit` tool with structured `test_failures`.
    JunitJson,
    /// JSON representation of perf findings (`delta_percent`, `tolerance_percent`, and `direction` presence/omission).
    PerfJson,
    /// Markdown rendering of `higher-is-better` regression (`floor`) and improvement (`+X.X%`).
    PerfMarkdownHigher,
    /// `--format github` rendering across SARIF (with/without col, workspace prefix), BMF, `JUnit`, and failed tools.
    GithubChannels,
    /// `--format github` escaping for `%`, `\r`, `\n`, `:`, `,` in property values and message body.
    GithubEscaping,
    /// `--format github` on a clean passing check emits no annotations.
    GithubClean,
    /// Non-default `--root` propagates into unseeded, improved-withheld, and resolved perf hints.
    PerfRootedHints,
    /// `--format github` propagates non-default `--root` into resolved SARIF and perf remediation hints.
    GithubRootedHints,
    /// `check --plan` prints a crisp summary footer and additive JSON `summary` counts.
    PlanSummary,
    /// Perf-only check run omits empty SARIF counters while mixed SARIF+perf keeps them.
    PerfOnlyVsMixed,
    /// Shifted `Standing::Suppressed` in-source ignore prints a re-key note without altering JSON.
    ShiftedSuppressedTerminal,
    /// Shifted `Standing::Reported` baselined findings print a plural note with `--root` propagated.
    ShiftedReportedRooted,
    /// Non-matching `new` and `resolved` pairs (path, standing, rule, level, whole-file) emit no shifted note.
    ShiftedNonMatching,
    /// `--format github` annotates shifted `Suppressed` and `Reported` pairs with `--root` propagated.
    ShiftedGithubRooted,
    /// Shifted pair count caps at `min(new, resolved)` and `--format github` omits `--root` on default root.
    ShiftedMinCapAndDefaultGithub,
    /// `--jobs` parses into `Concurrency` or refuses 0.
    JobsFlag(Vec<&'static str>),
}

/// The perf outcomes a run comes to.
#[derive(Clone, Copy, Debug)]
enum Outcomes {
    /// A median over its best with zero tolerance.
    Regressed,
    /// A median over its best with a configured tolerance.
    RegressedTolerance,
    /// A median over a zero best (no percentage delta).
    RegressedZeroBest,
    /// Higher-is-better: a median below its floor with a configured tolerance.
    HigherRegressed,
    /// Higher-is-better: tolerance >= 100 clamps floor cleanly to 0.
    HigherRegressedOverHundredTol,
    /// A median with no record.
    Unseeded,
    /// A median under its best.
    Improved,
    /// Higher-is-better: a median above its best.
    HigherImproved,
    /// Higher-is-better: a median above a zero best (no percentage delta).
    HigherImprovedZeroBest,
    /// A median very slightly under its best (avoids `-0.0%`).
    ImprovedTiny,
    /// A median under its best, in a run that leaves the lock as it is.
    ImprovedWithheld,
    /// A record the tool no longer reports.
    Resolved,
    /// Medians within their record.
    Held,
    /// Nothing at all.
    Nothing,
}

/// What a row asks of the schemas.
type Input = Question;
/// What the question answers.
type Value = std::borrow::Cow<'static, str>;
/// What a refusal says: the refused line's error, or the outcome an unanswered product ends the command as.
type Failure = String;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("json_exposes_full_captured_failure_streams"),
        word: Word::Succeeds,
        input: || Question::FailureJson,
        expect: Expect::Value(std::borrow::Cow::Borrowed("captured")),
    },
    Case {
        name: CaseName("junit_test_failures_format_actionable_lines_with_and_without_location"),
        word: Word::Succeeds,
        input: || Question::SaidJunit,
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "tests/auth.py:42: unit: auth.login::test_bad: expected 200\n  assert 401 == 200\nunit: auth.token::test_crash: timeout",
        )),
    },
    Case {
        name: CaseName("junit_json_exposes_tests_failed_and_structured_test_failures"),
        word: Word::Succeeds,
        input: || Question::JunitJson,
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "tests-failed|2|tests/auth.py:42",
        )),
    },
    Case {
        name: CaseName(
            "suppressed_findings_are_their_own_list_with_their_reason_and_records_keep_their_counts",
        ),
        word: Word::Succeeds,
        input: || Question::Judged,
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            r#"[{"column":null,"count":1,"fingerprint":"00000000000000ff","level":"warning","line":null,"message":"m","path":"src/b.rs","remaining":1,"rule":"r","status":"resolved","tool":"lint"}] | [{"column":null,"fingerprint":"00000000000000ff","level":"warning","line":1,"message":"m","path":"src/a.rs","reason":"generated","rule":"r","status":"new","tool":"lint"}] | [{"column":null,"count":2,"fingerprint":"00000000000000ff","level":"warning","line":null,"message":"m","path":"src/b.rs","rule":"r","status":"accepted","tool":"lint","why":"tool-not-run"}]"#,
        )),
    },
    Case {
        name: CaseName("since_becomes_a_request_against_its_revision"),
        word: Word::Succeeds,
        input: || Question::Line(vec!["--diff", "origin/main"]),
        expect: Expect::Value(std::borrow::Cow::Borrowed("since All")),
    },
    Case {
        name: CaseName("no_since_is_judged_against_the_lock"),
        word: Word::Succeeds,
        input: || Question::Line(Vec::new()),
        expect: Expect::Value(std::borrow::Cow::Borrowed("lock All")),
    },
    Case {
        name: CaseName("groups_are_comma_separated"),
        word: Word::Succeeds,
        input: || Question::Line(vec!["--groups", "lint,test"]),
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "lock Only([Group(\"lint\"), Group(\"test\")])",
        )),
    },
    Case {
        name: CaseName("groups_may_be_repeated"),
        word: Word::Succeeds,
        input: || Question::Line(vec!["--groups", "perf", "--groups", "test"]),
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "lock Only([Group(\"perf\"), Group(\"test\")])",
        )),
    },
    Case {
        name: CaseName("a_regression_names_the_benchmark_measure_value_and_best"),
        word: Word::Succeeds,
        input: || Question::Perf(Outcomes::Regressed),
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "regressed: check/wall-ms 100 -> 120 (+20.0%, tolerance 0%, ceiling 100) (bench)\n|; perf: 1 regressed, 0 unseeded, 0 improved, 0 resolved, 0 held",
        )),
    },
    Case {
        name: CaseName("a_regression_with_tolerance_shows_delta_tolerance_and_ceiling"),
        word: Word::Succeeds,
        input: || Question::Perf(Outcomes::RegressedTolerance),
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "regressed: check/wall-ms 520 -> 560 (+7.7%, tolerance 5%, ceiling 546) (bench)\n|; perf: 1 regressed, 0 unseeded, 0 improved, 0 resolved, 0 held",
        )),
    },
    Case {
        name: CaseName("a_regression_against_zero_best_omits_percentage_delta"),
        word: Word::Succeeds,
        input: || Question::Perf(Outcomes::RegressedZeroBest),
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "regressed: check/wall-ms 0 -> 12 (tolerance 5%, ceiling 0) (bench)\n|; perf: 1 regressed, 0 unseeded, 0 improved, 0 resolved, 0 held",
        )),
    },
    Case {
        name: CaseName("a_higher_is_better_regression_shows_negative_delta_and_floor"),
        word: Word::Succeeds,
        input: || Question::Perf(Outcomes::HigherRegressed),
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "regressed: check/wall-ms 80 -> 72 (-10.0%, tolerance 5%, floor 76) (bench)\n|; perf: 1 regressed, 0 unseeded, 0 improved, 0 resolved, 0 held",
        )),
    },
    Case {
        name: CaseName(
            "a_higher_is_better_regression_with_tolerance_over_100_clamps_floor_to_zero",
        ),
        word: Word::Succeeds,
        input: || Question::Perf(Outcomes::HigherRegressedOverHundredTol),
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "regressed: check/wall-ms 80 -> 0 (-100.0%, tolerance 120%, floor 0) (bench)\n|; perf: 1 regressed, 0 unseeded, 0 improved, 0 resolved, 0 held",
        )),
    },
    Case {
        name: CaseName("an_unseeded_median_says_how_to_seed_it"),
        word: Word::Succeeds,
        input: || Question::Perf(Outcomes::Unseeded),
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "unseeded: check/wall-ms 120; seed with `asymptote up --reason <why> --tool bench`\n|; perf: 0 regressed, 1 unseeded, 0 improved, 0 resolved, 0 held",
        )),
    },
    Case {
        name: CaseName("an_improvement_says_to_commit_the_lock"),
        word: Word::Succeeds,
        input: || Question::Perf(Outcomes::Improved),
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "improved: check/wall-ms 100 -> 70 (-30.0%), commit the lock (bench)\n|; perf: 0 regressed, 0 unseeded, 1 improved, 0 resolved, 0 held",
        )),
    },
    Case {
        name: CaseName("a_higher_is_better_improvement_shows_positive_delta"),
        word: Word::Succeeds,
        input: || Question::Perf(Outcomes::HigherImproved),
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "improved: check/wall-ms 80 -> 88 (+10.0%), commit the lock (bench)\n|; perf: 0 regressed, 0 unseeded, 1 improved, 0 resolved, 0 held",
        )),
    },
    Case {
        name: CaseName("a_higher_is_better_improvement_from_zero_best_omits_percentage_delta"),
        word: Word::Succeeds,
        input: || Question::Perf(Outcomes::HigherImprovedZeroBest),
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "improved: check/wall-ms 0 -> 25, commit the lock (bench)\n|; perf: 0 regressed, 0 unseeded, 1 improved, 0 resolved, 0 held",
        )),
    },
    Case {
        name: CaseName("a_tiny_improvement_normalizes_negative_zero_delta"),
        word: Word::Succeeds,
        input: || Question::Perf(Outcomes::ImprovedTiny),
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "improved: check/wall-ms 10000 -> 9996 (+0.0%), commit the lock (bench)\n|; perf: 0 regressed, 0 unseeded, 1 improved, 0 resolved, 0 held",
        )),
    },
    Case {
        name: CaseName("an_improvement_in_a_run_that_leaves_the_lock_says_so"),
        word: Word::Succeeds,
        input: || Question::Perf(Outcomes::ImprovedWithheld),
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "improved: check/wall-ms 100 -> 70 (-30.0%), the lock is left as it is: a plain `asymptote check` rewrites the best (bench)\n|; perf: 0 regressed, 0 unseeded, 1 improved, 0 resolved, 0 held",
        )),
    },
    Case {
        name: CaseName("perf_json_exposes_finite_delta_tolerance_and_direction"),
        word: Word::Succeeds,
        input: || Question::PerfJson,
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "regressed:20.0:5:lower-is-better|regressed:none:5:lower-is-better|regressed:-10.0:5:higher-is-better|unseeded:none:none:none|improved:-30.0:none:lower-is-better|improved:10.0:none:higher-is-better|resolved:none:none:none",
        )),
    },
    Case {
        name: CaseName("markdown_renders_higher_is_better_floor_and_positive_improvement"),
        word: Word::Succeeds,
        input: || Question::PerfMarkdownHigher,
        expect: Expect::Value(std::borrow::Cow::Borrowed(concat!(
            "regressed: check/line-percent 80 -> 72 (-10.0%, tolerance 5%, floor 76) (cov)\n",
            "improved: check/branch-percent 80 -> 88 (+10.0%), commit the lock (cov)\n",
            "0 new, 0 resolved; perf: 1 regressed, 0 unseeded, 1 improved, 0 resolved, 0 held\n",
        ))),
    },
    Case {
        name: CaseName(
            "github_format_covers_sarif_bmf_junit_and_failed_tools_with_workspace_paths",
        ),
        word: Word::Succeeds,
        input: || Question::GithubChannels,
        expect: Expect::Value(std::borrow::Cow::Borrowed(concat!(
            "::error file=crates/a/src/a.rs,line=12,col=5,title=clippy/clippy%3A%3Aunwrap_used::used unwrap\n",
            "::error file=crates/a/src/b.rs,line=3,title=lint/no-col::missing col\n",
            "::error file=crates/a/src/c.rs,title=lint/file-only::whole file\n",
            "::error title=bench regression%3A check/wall-ms::520 -> 560 (+7.7%25, tolerance 5%25, ceiling 546)\n",
            "::error title=cov regression%3A check/line-percent::80 -> 72 (-10.0%25, tolerance 5%25, floor 76)\n",
            "::error title=bench unseeded%3A check/cpu-ms::42; seed with `asymptote up --reason <why> --tool bench`\n",
            "::notice title=bench improvement%3A check/mem-mb::100 -> 70 (-30.0%25), commit the lock\n",
            "::notice title=cov improvement%3A check/branch-percent::80 -> 88 (+10.0%25), commit the lock\n",
            "::error file=crates/a/tests/auth.py,line=42,title=unit%3A auth.login%3A%3Atest_bad::expected 200%0Aassert 401 == 200\n",
            "::error title=unit%3A auth.token%3A%3Atest_crash::timeout\n",
            "::error title=ci-tests failed (exit 1)::line 1%0Aline 2\n",
            "::error title=slow failed (timed out)::ran past its timeout of 30 s\n",
            "::error title=sig failed (signal)::killed\n",
            "::error title=bad-sarif failed (unreadable)::invalid json%0Anear EOF\n",
        ))),
    },
    Case {
        name: CaseName("github_format_escapes_properties_and_message_bodies"),
        word: Word::Succeeds,
        input: || Question::GithubEscaping,
        expect: Expect::Value(std::borrow::Cow::Borrowed(concat!(
            "::error title=tool/empty-path::no file emitted\n",
            "::error file=crates/a/src/a%2Cb%3Ac%25d.rs,line=7,title=tool%3A1/rule%2C2%253::100%25 fail: a,b%0D%0Anext\n",
            "::error file=crates/a/tests/win.py,line=9,title=unit%3A suite%3A%3Atest_win::win path\n",
        ))),
    },
    Case {
        name: CaseName("github_format_emits_nothing_when_check_is_clean"),
        word: Word::Succeeds,
        input: || Question::GithubClean,
        expect: Expect::Value(std::borrow::Cow::Borrowed("")),
    },
    Case {
        name: CaseName("a_record_no_longer_reported_is_resolved"),
        word: Word::Succeeds,
        input: || Question::Perf(Outcomes::Resolved),
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "resolved: check/wall-ms is no longer reported by bench; `asymptote down` drops its record\n|; perf: 0 regressed, 0 unseeded, 0 improved, 1 resolved, 0 held",
        )),
    },
    Case {
        name: CaseName("medians_within_their_record_print_only_the_counts"),
        word: Word::Succeeds,
        input: || Question::Perf(Outcomes::Held),
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "|; perf: 0 regressed, 0 unseeded, 0 improved, 0 resolved, 2 held",
        )),
    },
    Case {
        name: CaseName("a_run_that_measured_nothing_prints_nothing_of_perf"),
        word: Word::Succeeds,
        input: || Question::Perf(Outcomes::Nothing),
        expect: Expect::Value(std::borrow::Cow::Borrowed("")),
    },
    Case {
        name: CaseName("a_workspace_ends_as_the_worst_of_its_products"),
        word: Word::Succeeds,
        input: || {
            Question::Printed(
                Layout::Workspace,
                vec![
                    ("crates/a", Verdict::Changed),
                    ("crates/b", Verdict::Undetermined),
                ],
            )
        },
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "crates/a: 0 new, 0 resolved\ncrates/b: 0 new, 0 resolved\n|Error",
        )),
    },
    Case {
        name: CaseName(
            "a_workspace_of_clean_products_succeeds_with_each_line_prefixed_by_its_path",
        ),
        word: Word::Succeeds,
        input: || {
            Question::Printed(
                Layout::Workspace,
                vec![(".", Verdict::Pass), ("crates/a", Verdict::Pass)],
            )
        },
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            ".: 0 new, 0 resolved\ncrates/a: 0 new, 0 resolved\n|Success",
        )),
    },
    Case {
        name: CaseName("a_workspace_with_something_new_fails"),
        word: Word::Succeeds,
        input: || {
            Question::Printed(
                Layout::Workspace,
                vec![("crates/a", Verdict::Changed), ("crates/b", Verdict::Pass)],
            )
        },
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "crates/a: 0 new, 0 resolved\ncrates/b: 0 new, 0 resolved\n|Failure",
        )),
    },
    Case {
        name: CaseName("one_product_prints_as_it_always_did"),
        word: Word::Succeeds,
        input: || Question::Printed(Layout::Product, vec![(".", Verdict::Pass)]),
        expect: Expect::Value(std::borrow::Cow::Borrowed("0 new, 0 resolved\n|Success")),
    },
    Case {
        name: CaseName("a_blank_diff_is_refused"),
        word: Word::Refuses,
        input: || Question::Line(vec!["--diff", " "]),
        expect: Expect::Refusal(|said| said.contains("--diff")),
    },
    Case {
        name: CaseName("a_fix_under_a_dry_run_is_refused_because_a_fix_command_writes"),
        word: Word::Refuses,
        input: || Question::Previewed(vec!["--fix"]),
        expect: Expect::Refusal(|said| said.contains("--fix") && said.contains("--dry-run")),
    },
    Case {
        name: CaseName("a_check_under_a_dry_run_is_a_request"),
        word: Word::Succeeds,
        input: || Question::Previewed(Vec::new()),
        expect: Expect::Value(std::borrow::Cow::Borrowed("lock All")),
    },
    Case {
        name: CaseName("one_product_that_cannot_answer_ends_the_command_as_an_error"),
        word: Word::Refuses,
        input: || Question::Unanswered,
        expect: Expect::Refusal(|said| said == "Error"),
    },
    Case {
        name: CaseName("a_hook_asked_of_a_manifest_that_maps_none_says_how_to_map_it"),
        word: Word::Succeeds,
        input: || Question::Refused(""),
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "`--hook pre-push` is not mapped in the root asymptote.toml: asymptote.toml maps no git hooks; add [hooks] pre-push = [\"<group>\"]",
        )),
    },
    Case {
        name: CaseName("a_hook_asked_of_a_manifest_that_maps_others_lists_them"),
        word: Word::Succeeds,
        input: || Question::Refused("pre-commit"),
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "`--hook pre-push` is not mapped in the root asymptote.toml: it maps pre-commit",
        )),
    },
    Case {
        name: CaseName("a_failed_fix_is_in_the_json_as_how_it_ended"),
        word: Word::Succeeds,
        input: || Question::FixJson(true),
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            r#"[{"error":{"code":2,"ended":"exited","said":"cannot fix\nthe second line"},"tool":"lint"}]"#,
        )),
    },
    Case {
        name: CaseName("a_tool_that_failed_is_said_on_stderr_whatever_the_format"),
        word: Word::Succeeds,
        input: || Question::Said(Layout::Product),
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "lint: fix exited 2: cannot fix\nbench: failed: exited 4: TOOL-ERR",
        )),
    },
    Case {
        name: CaseName("a_workspace_says_a_failed_tool_under_its_products_path"),
        word: Word::Succeeds,
        input: || Question::Said(Layout::Workspace),
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "crates/a: lint: fix exited 2: cannot fix\ncrates/a: bench: failed: exited 4: TOOL-ERR",
        )),
    },
    Case {
        name: CaseName("a_failed_tool_with_an_empty_tail_has_no_trailing_colon"),
        word: Word::Succeeds,
        input: || Question::SaidTail(""),
        expect: Expect::Value(std::borrow::Cow::Borrowed("ci-tests: failed: exited 1")),
    },
    Case {
        name: CaseName("a_failed_tool_with_a_multiline_tail_prints_all_lines"),
        word: Word::Succeeds,
        input: || {
            Question::SaidTail("ci/foo_test.py:42: AssertionError\nFAILED ci/foo_test.py::test_x")
        },
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "ci-tests: failed: exited 1: ci/foo_test.py:42: AssertionError\nFAILED ci/foo_test.py::test_x",
        )),
    },
    Case {
        name: CaseName("groups_the_tools_declare_are_known"),
        word: Word::Succeeds,
        input: || Question::Known(vec!["--groups", "perf,lint"]),
        expect: Expect::Value(std::borrow::Cow::Borrowed("known")),
    },
    Case {
        name: CaseName("no_groups_runs_every_tool_and_is_known"),
        word: Word::Succeeds,
        input: || Question::Known(Vec::new()),
        expect: Expect::Value(std::borrow::Cow::Borrowed("known")),
    },
    Case {
        name: CaseName("a_group_no_tool_declares_is_refused_naming_those_they_do"),
        word: Word::Refuses,
        input: || Question::Known(vec!["--groups", "lint,nosuch"]),
        expect: Expect::Refusal(|said| {
            said == "`--groups nosuch` names a group no tool declares: they declare lint, perf"
        }),
    },
    Case {
        name: CaseName("a_fix_that_succeeds_leaves_no_trace_in_the_json"),
        word: Word::Succeeds,
        input: || Question::FixJson(false),
        expect: Expect::Value(std::borrow::Cow::Borrowed("absent")),
    },
    Case {
        name: CaseName("non_default_root_appears_in_all_perf_remediation_hints"),
        word: Word::Succeeds,
        input: || Question::PerfRootedHints,
        expect: Expect::Value(std::borrow::Cow::Borrowed(concat!(
            "unseeded: check/wall-ms 120; seed with `asymptote up --root projects/asymptote --reason <why> --tool bench`\n",
            "improved: check/wall-ms 100 -> 70 (-30.0%), the lock is left as it is: a plain `asymptote check --root projects/asymptote` rewrites the best (bench)\n",
            "resolved: check/wall-ms is no longer reported by bench; `asymptote down --root projects/asymptote` drops its record\n",
        ))),
    },
    Case {
        name: CaseName("github_format_includes_non_default_root_in_remediation_hints"),
        word: Word::Succeeds,
        input: || Question::GithubRootedHints,
        expect: Expect::Value(std::borrow::Cow::Borrowed(concat!(
            "::error file=src/a.rs,title=lint/r::old finding (resolved; run `asymptote down --root 'my proj'`)\n",
            "::error title=bench unseeded%3A check/wall-ms::42; seed with `asymptote up --root 'my proj' --reason <why> --tool bench`\n",
            "::notice title=bench improvement%3A check/wall-ms::100 -> 70 (-30.0%25), the lock is left as it is: a plain `asymptote check --root 'my proj'` rewrites the best\n",
            "::error title=bench resolved%3A check/wall-ms::no longer reported by bench; `asymptote down --root 'my proj'` drops its record\n",
        ))),
    },
    Case {
        name: CaseName("check_plan_prints_summary_footer_and_additive_json_counts"),
        word: Word::Succeeds,
        input: || Question::PlanSummary,
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "RUN  bench (untargeted)\nSKIP clippy (outside --tool)\nSKIP fmt (outside --tool)\n1 to run, 2 skipped\n|1:2",
        )),
    },
    Case {
        name: CaseName("perf_only_check_omits_empty_sarif_counters_while_mixed_keeps_them"),
        word: Word::Succeeds,
        input: || Question::PerfOnlyVsMixed,
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "perf: 0 regressed, 0 unseeded, 0 improved, 0 resolved, 8 held\n|0 new, 0 resolved; perf: 0 regressed, 0 unseeded, 0 improved, 0 resolved, 8 held\n",
        )),
    },
    Case {
        name: CaseName("shifted_in_source_ignore_prints_rekey_note_and_preserves_json"),
        word: Word::Succeeds,
        input: || Question::ShiftedSuppressedTerminal,
        expect: Expect::Value(std::borrow::Cow::Borrowed(concat!(
            "src/use_case.rs: tastemaker/no-ok-on-result: `ok` drops this error (resolved)\n",
            "src/use_case.rs:1100:13: tastemaker/no-ok-on-result: `ok` drops this error (an in-source ignore)\n",
            "note: 1 in-source ignore likely shifted line fingerprint (line text, inline comment, or enclosing item changed); run `asymptote down` to re-key it\n",
            "1 new, 1 resolved\n",
            "|json-unchanged",
        ))),
    },
    Case {
        name: CaseName("shifted_reported_findings_print_plural_note_with_root_flag"),
        word: Word::Succeeds,
        input: || Question::ShiftedReportedRooted,
        expect: Expect::Value(std::borrow::Cow::Borrowed(concat!(
            "src/a.rs: cargo-clippy/clippy::as_conversions: casting is discouraged (resolved)\n",
            "src/a.rs:12:5: cargo-clippy/clippy::as_conversions: casting is discouraged\n",
            "src/a.rs:20:5: cargo-clippy/clippy::as_conversions: casting is discouraged\n",
            "note: 2 baselined findings likely shifted line fingerprint (line text, wrapping, or enclosing item changed); fix them, keep the baselined lines unchanged, or re-baseline with `asymptote up --root projects/tastemaker --reason <why>` and `asymptote down --root projects/tastemaker`\n",
            "2 new, 1 resolved\n",
        ))),
    },
    Case {
        name: CaseName("non_matching_new_and_resolved_pairs_emit_no_shifted_hint"),
        word: Word::Succeeds,
        input: || Question::ShiftedNonMatching,
        expect: Expect::Value(std::borrow::Cow::Borrowed("no-shifted-hints")),
    },
    Case {
        name: CaseName("github_format_annotates_shifted_suppressed_and_reported_pairs_with_root"),
        word: Word::Succeeds,
        input: || Question::ShiftedGithubRooted,
        expect: Expect::Value(std::borrow::Cow::Borrowed(concat!(
            "::error file=src/a.rs,title=cargo-clippy/clippy%3A%3Aas_conversions::casting is discouraged (resolved; baselined line fingerprint likely shifted; fix it, keep the baselined line unchanged, or re-baseline with `asymptote up --root projects/tastemaker --reason <why>` and `asymptote down --root projects/tastemaker`)\n",
            "::error file=src/a.rs,line=12,col=5,title=cargo-clippy/clippy%3A%3Aas_conversions::casting is discouraged (baselined line fingerprint likely shifted; fix it, keep the baselined line unchanged, or re-baseline with `asymptote up --root projects/tastemaker --reason <why>` and `asymptote down --root projects/tastemaker`)\n",
            "::error file=src/use_case.rs,title=tastemaker/no-ok-on-result::`ok` drops this error (resolved; in-source ignore line fingerprint likely shifted; run `asymptote down --root projects/tastemaker` to re-key)\n",
            "::error file=src/use_case.rs,line=1100,col=13,title=tastemaker/no-ok-on-result::`ok` drops this error (an in-source ignore; line fingerprint likely shifted; run `asymptote down --root projects/tastemaker` to re-key)\n",
        ))),
    },
    Case {
        name: CaseName("shifted_pair_count_caps_at_min_and_default_root_github_omits_root_flag"),
        word: Word::Succeeds,
        input: || Question::ShiftedMinCapAndDefaultGithub,
        expect: Expect::Value(std::borrow::Cow::Borrowed(concat!(
            "src/a.rs: lint/r: msg (resolved)\n",
            "src/a.rs:10:1: lint/r: msg\n",
            "src/a.rs:11:1: lint/r: msg\n",
            "src/a.rs:12:1: lint/r: msg\n",
            "note: 1 baselined finding likely shifted line fingerprint (line text, wrapping, or enclosing item changed); fix it, keep the baselined line unchanged, or re-baseline with `asymptote up --reason <why>` and `asymptote down`\n",
            "3 new, 1 resolved\n",
            "|",
            "::error file=src/a.rs,title=lint/r::msg (resolved; baselined line fingerprint likely shifted; fix it, keep the baselined line unchanged, or re-baseline with `asymptote up --reason <why>` and `asymptote down`)\n",
            "::error file=src/a.rs,line=10,col=1,title=lint/r::msg (baselined line fingerprint likely shifted; fix it, keep the baselined line unchanged, or re-baseline with `asymptote up --reason <why>` and `asymptote down`)\n",
            "::error file=src/a.rs,line=11,col=1,title=lint/r::msg (baselined line fingerprint likely shifted; fix it, keep the baselined line unchanged, or re-baseline with `asymptote up --reason <why>` and `asymptote down`)\n",
            "::error file=src/a.rs,line=12,col=1,title=lint/r::msg (baselined line fingerprint likely shifted; fix it, keep the baselined line unchanged, or re-baseline with `asymptote up --reason <why>` and `asymptote down`)\n",
        ))),
    },
    Case {
        name: CaseName("jobs_flag_sets_override_concurrency"),
        word: Word::Succeeds,
        input: || Question::JobsFlag(vec!["--jobs", "4"]),
        expect: Expect::Value(std::borrow::Cow::Borrowed("Override(Jobs(4))")),
    },
    Case {
        name: CaseName("jobs_flag_zero_is_refused"),
        word: Word::Refuses,
        input: || Question::JobsFlag(vec!["--jobs", "0"]),
        expect: Expect::Refusal(|actual| {
            actual == "`--jobs` is a positive number of concurrent tools, not 0"
        }),
    },
];

/// Reads a command line into this command's arguments.
#[derive(clap::Parser)]
struct Line {
    #[command(flatten)]
    arguments: CheckArguments,
}

fn record() -> PerfRecord {
    PerfRecord {
        key: PerfKey {
            tool: ToolId("bench".into()),
            benchmark: BenchmarkName("check".into()),
            measure: MeasureName("wall-ms".into()),
        },
        best: Number(100.0),
        reasons: vec![Reason("seeded".into())],
    }
}

fn regression(best: f64, value: f64, tolerance: u32, direction: Direction) -> Regression {
    Regression {
        record: PerfRecord {
            best: Number(best),
            ..record()
        },
        value: Number(value),
        tolerance: Percent(tolerance),
        direction,
    }
}

fn improvement(best: f64, value: f64, direction: Direction) -> Improvement {
    Improvement {
        record: PerfRecord {
            best: Number(best),
            ..record()
        },
        value: Number(value),
        direction,
    }
}

/// The perf lines of `outcome`, then `|` and its counts when it has any to say.
fn perf(outcomes: Outcomes) -> String {
    let low = Direction::LowerIsBetter;
    let high = Direction::HigherIsBetter;
    let mut outcome = PerfOutcome::default();
    match outcomes {
        Outcomes::Regressed => outcome.regressed.push(regression(100.0, 120.0, 0, low)),
        Outcomes::RegressedTolerance => outcome.regressed.push(regression(520.0, 560.0, 5, low)),
        Outcomes::RegressedZeroBest => outcome.regressed.push(regression(0.0, 12.0, 5, low)),
        Outcomes::HigherRegressed => outcome.regressed.push(regression(80.0, 72.0, 5, high)),
        Outcomes::HigherRegressedOverHundredTol => {
            outcome.regressed.push(regression(80.0, 0.0, 120, high));
        }
        Outcomes::Unseeded => outcome.unseeded.push(Unseeded {
            key: record().key,
            value: Number(120.0),
        }),
        Outcomes::Improved => outcome.improved.push(improvement(100.0, 70.0, low)),
        Outcomes::HigherImproved => outcome.improved.push(improvement(80.0, 88.0, high)),
        Outcomes::HigherImprovedZeroBest => outcome.improved.push(improvement(0.0, 25.0, high)),
        Outcomes::ImprovedTiny => outcome.improved.push(improvement(10_000.0, 9_996.0, low)),
        Outcomes::ImprovedWithheld => {
            outcome.improved.push(improvement(100.0, 70.0, low));
            outcome.rewriting = Rewriting::Withheld;
        }
        Outcomes::Resolved => outcome.resolved.push(record()),
        Outcomes::Held => outcome.held = Count(2),
        Outcomes::Nothing => {}
    }
    let schema = PerfSchema::from(&outcome);
    // One finding per judged measure: every regression, unseeded measure, improvement and resolved record.
    assert_eq!(
        schema.findings.len(),
        outcome.regressed.len()
            + outcome.unseeded.len()
            + outcome.improved.len()
            + outcome.resolved.len()
    );
    let lines = Printed(&schema, false).to_string();
    if schema.spoke() {
        format!("{lines}|{}", Printed(&schema, true))
    } else {
        lines
    }
}

/// A perf schema's lines, or its counts.
struct Printed<'a>(&'a PerfSchema, bool);

impl std::fmt::Display for Printed<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.1 {
            self.0.counts(f)
        } else {
            self.0.lines(f)
        }
    }
}

/// A report of one product that ran no tool and ends as `verdict`.
fn report(verdict: Verdict) -> CheckReport {
    CheckReport {
        root: ProductRoot("/p".into()),
        runs: Vec::new(),
        outcome: asymptote_values::domain::judgement::types::Judgement::default(),
        verdict,
        against: Against::Lock,
        perf: PerfOutcome::default(),
        failed_fixes: Vec::new(),
        planned: Vec::new(),
    }
}

/// The JSON lists of a run with a new suppressed violation, a resolved record and an unjudged one.
fn judged() -> Result<String, String> {
    use asymptote_values::domain::judgement::types::{Resolution, Resolved, Stale, StaleReason};
    use asymptote_values::domain::operations::types::{Day, Provenance, Record};
    use asymptote_values::domain::violations::types::{
        Fingerprint, Fingerprinted, Id, Justification, Key, Level, LineNumber, MessageText, Place,
        RepoPath, RuleId, Standing, Suppression, Violation,
    };
    let mut checked = report(Verdict::Changed);
    checked.outcome.new.push(Violation {
        path: RepoPath("src/a.rs".into()),
        place: Place::Line(LineNumber(1)),
        tool: ToolId("lint".into()),
        rule: RuleId("r".into()),
        level: Level::Warning,
        suppression: Suppression::Suppressed(Justification("generated".into())),
        message: MessageText("m".into()),
        fingerprint: Fingerprinted::Known(Fingerprint(255)),
    });
    let record = Record {
        id: Id("x".into()),
        key: Key {
            tool: ToolId("lint".into()),
            rule: RuleId("r".into()),
            path: RepoPath("src/b.rs".into()),
            level: Level::Warning,
            standing: Standing::Reported,
            fingerprint: Fingerprint(255),
        },
        count: Count(2),
        message: MessageText("m".into()),
        since_rev: Provenance::Unknown,
        since: Day("2026-10-28".into()),
        reasons: vec![Reason("why".into())],
    };
    checked.outcome.resolved.push(Resolved {
        record: record.clone(),
        count: Count(1),
        remaining: Count(1),
        resolution: Resolution::NotReported,
    });
    checked.outcome.stale.push(Stale {
        record,
        reason: StaleReason::ToolNotRun,
    });
    let json = serde_json::to_value(super::CheckReportSchema::from(&checked))
        .map_err(|error| error.to_string())?;
    let list = |name: &str| {
        json.get(name)
            .map_or_else(|| "absent".to_owned(), ToString::to_string)
    };
    Ok(format!(
        "{} | {} | {}",
        list("violations"),
        list("suppressed"),
        list("unjudged")
    ))
}

/// The lines said on stderr for a product, at `crates/a` in a workspace, whose fix and tool failed.
fn said(layout: Layout) -> String {
    let mut checked = report(Verdict::Undetermined);
    checked.failed_fixes.push(FailedFix {
        tool: ToolId("lint".into()),
        failure: asymptote_values::domain::judgement::types::Failure::Exited {
            code: Code(2),
            stderr: Tail("cannot fix".into()),
        },
    });
    checked.runs.push(ToolRun {
        failure_output: asymptote_values::domain::reports::types::FailureOutput::Unavailable,
        run: Run {
            tool: ToolId("bench".into()),
            status: Status::Failed(RunFailure::Exited {
                code: Code(4),
                stderr: Tail("TOOL-ERR".into()),
            }),
            inventory: Inventory::Undeclared,
            reported: std::collections::BTreeSet::new(),
        },
        reuse: Reuse::Ran,
    });
    let path = match layout {
        Layout::Product => ".",
        Layout::Workspace => "crates/a",
    };
    let checked = vec![super::CheckedSchema {
        path: path.to_owned(),
        answer: Ok(checked),
    }];
    super::said(layout, &checked).join("\n")
}

/// Test edge with the given output format and optional relative `--root` subpath under `/repo`.
fn test_edge(format: crate::output::Format, root: Option<&str>) -> crate::edge::Edge {
    let start = match root {
        Some(sub) => format!("/repo/{sub}"),
        None => "/repo".to_owned(),
    };
    crate::edge::Edge {
        start: ProductRoot(start.into()),
        here: ProductRoot("/repo".into()),
        store: std::path::PathBuf::from(asymptote_values::domain::operations::constants::CACHE),
        build: asymptote_core::outbound::check_store::types::Build("test".into()),
        format,
        writing: asymptote_core::domain::ratchet::types::Writing::Write,
    }
}

/// The request the arguments after `check` become at an edge that writes as `writing` says, or why the schemas refused them.
fn requested(
    line: Vec<&'static str>,
    writing: asymptote_core::domain::ratchet::types::Writing,
) -> Result<CheckRequest, String> {
    let parsed = <Line as clap::Parser>::try_parse_from(std::iter::once("check").chain(line))
        .map_err(|error| error.to_string())?;
    let edge = crate::edge::Edge {
        start: ProductRoot("/repo".into()),
        here: ProductRoot("/repo".into()),
        store: std::path::PathBuf::from(asymptote_values::domain::operations::constants::CACHE),
        build: asymptote_core::outbound::check_store::types::Build("test".into()),
        format: crate::output::Format::Terminal,
        writing,
    };
    let request = super::request(
        parsed.arguments.diff,
        parsed.arguments.files,
        parsed.arguments.hook.as_deref(),
        parsed.arguments.fix,
        parsed.arguments.groups,
        parsed.arguments.tool,
        &edge,
    )
    .map(|request| super::planned(request, parsed.arguments.plan))
    .map_err(|error| error.to_string())?;
    super::with_jobs(request, parsed.arguments.jobs).map_err(|error| error.to_string())
}

/// Answers the row's question, or says why the schemas refused it.
/// JSON exposes full streams and the exact process status, including empty observed stderr.
fn failure_json() -> Result<String, Failure> {
    use asymptote_values::domain::reports::types::{DiagnosticText, FailureOutput, Stamped};
    let mut checked = report(Verdict::Undetermined);
    checked.runs.push(ToolRun {
        run: Run {
            tool: ToolId("stdout-tool".into()),
            status: Status::Failed(RunFailure::Exited {
                code: Code(7),
                stderr: Tail::default(),
            }),
            inventory: Inventory::Undeclared,
            reported: std::collections::BTreeSet::new(),
        },
        reuse: Reuse::Ran,
        failure_output: FailureOutput::Captured {
            stdout: DiagnosticText("full stdout\n".repeat(400).into()),
            stderr: DiagnosticText::default(),
            inputs: Stamped::Unstamped,
        },
    });
    let json = serde_json::to_value(super::printed(&checked)).map_err(|error| error.to_string())?;
    let tool = json["tools"]
        .as_array()
        .and_then(|tools| tools.last())
        .ok_or("failed tool")?;
    assert_eq!(tool["error"]["code"], 7_i32, "failure identity unchanged");
    assert_eq!(
        tool["diagnostics"]["stdout"],
        "full stdout\n".repeat(400),
        "complete stdout printed"
    );
    assert_eq!(
        tool["diagnostics"]["stderr"], "",
        "observed empty stderr retained"
    );
    assert_eq!(
        tool["diagnostics"]["availability"], "captured",
        "capture is explicit"
    );
    Ok("captured".to_owned())
}

fn subject(question: Input) -> Result<Value, Failure> {
    let text = match question {
        Question::Line(line) => {
            let request = requested(line, asymptote_core::domain::ratchet::types::Writing::Write)?;
            let against = match request.against {
                Against::Since(_) => "since",
                Against::Lock | Against::Staged | Against::WorkingTree | Against::Files(_) => {
                    "lock"
                }
            };
            format!("{against} {:?}", request.groups)
        }
        Question::Previewed(line) => {
            let request = requested(
                line,
                asymptote_core::domain::ratchet::types::Writing::DryRun,
            )?;
            format!("lock {:?}", request.groups)
        }
        Question::Perf(outcomes) => perf(outcomes),
        Question::Printed(layout, verdicts) => {
            let products = verdicts
                .into_iter()
                .map(|(path, verdict)| (path.to_owned(), Ok(report(verdict))))
                .collect();
            let bmf_tools = std::collections::BTreeMap::new();
            let edge = test_edge(crate::output::Format::Terminal, None);
            let (printed, outcome) = answered(
                layout,
                &edge,
                asymptote_core::inbound::use_cases::check::types::CheckMode::Run,
                products,
                None,
                &bmf_tools,
            )
            .map_err(|outcome| format!("{outcome:?}"))?;
            format!("{printed}|{outcome:?}")
        }
        Question::Refused(mapped) => super::CheckSchemaError::Hook {
            given: "pre-push".to_owned(),
            mapped: mapped.to_owned(),
        }
        .to_string(),
        Question::Judged => judged()?,
        Question::FixJson(failed) => fix_json(failed)?,
        Question::Known(line) => {
            let request = requested(line, asymptote_core::domain::ratchet::types::Writing::Write)?;
            let declared = [
                Group("perf".into()),
                Group("lint".into()),
                Group("perf".into()),
            ];
            super::known(&request, None, &declared, &[]).map_err(|error| error.to_string())?;
            "known".to_owned()
        }
        Question::FailureJson => failure_json()?,
        Question::SaidJunit => said_junit(),
        Question::JunitJson => junit_json()?,
        Question::PerfJson => perf_json()?,
        Question::PerfMarkdownHigher => perf_markdown_higher()?,
        Question::GithubChannels => github_channels()?,
        Question::GithubEscaping => github_escaping()?,
        Question::GithubClean => github_clean()?,
        Question::PerfRootedHints => perf_rooted_hints(),
        Question::GithubRootedHints => github_rooted_hints()?,
        Question::PlanSummary => plan_summary()?,
        Question::PerfOnlyVsMixed => perf_only_vs_mixed()?,
        Question::ShiftedSuppressedTerminal => shifted_suppressed_terminal()?,
        Question::ShiftedReportedRooted => shifted_reported_rooted()?,
        Question::ShiftedNonMatching => shifted_non_matching()?,
        Question::ShiftedGithubRooted => shifted_github_rooted()?,
        Question::ShiftedMinCapAndDefaultGithub => shifted_min_cap_and_default_github()?,
        Question::JobsFlag(line) => {
            let request = requested(line, asymptote_core::domain::ratchet::types::Writing::Write)?;
            format!("{:?}", request.jobs)
        }
        Question::Said(layout) => said(layout),
        Question::SaidTail(tail) => said_tail(tail),
        Question::Unanswered => {
            let products = vec![(".".to_owned(), Err(CheckError::NoHead))];
            let bmf_tools = std::collections::BTreeMap::new();
            let edge = test_edge(crate::output::Format::Terminal, None);
            return answered(
                Layout::Product,
                &edge,
                asymptote_core::inbound::use_cases::check::types::CheckMode::Run,
                products,
                None,
                &bmf_tools,
            )
            .map(|_| Value::default())
            .map_err(|outcome| format!("{outcome:?}"));
        }
    };
    Ok(std::borrow::Cow::Owned(text))
}

/// Formats stderr lines for [`junit_report`].
fn said_junit() -> String {
    super::said(
        Layout::Product,
        &[super::CheckedSchema {
            path: ".".to_owned(),
            answer: Ok(junit_report()),
        }],
    )
    .join("\n")
}

/// Extracts the structured JSON fields for [`junit_report`].
fn junit_json() -> Result<String, Failure> {
    let checked = junit_report();
    let json = serde_json::to_value(super::CheckReportSchema::from(&checked))
        .map_err(|error| error.to_string())?;
    let tool = &json["tools"][0];
    let ended = tool["error"]["ended"].as_str().unwrap_or_default();
    let count = tool["test_failures"].as_array().map_or(0_usize, Vec::len);
    let file = tool["test_failures"][0]["file"]
        .as_str()
        .unwrap_or_default();
    let line = tool["test_failures"][0]["line"].as_u64().unwrap_or(0_u64);
    Ok(format!("{ended}|{count}|{file}:{line}"))
}

/// A report with one `JUnit` tool that reported two failing test cases (one located, one unlocated).
fn junit_report() -> CheckReport {
    use asymptote_values::domain::violations::types::{LineNumber, MessageText, RepoPath};
    let mut checked = report(Verdict::Undetermined);
    checked.runs.push(ToolRun {
        failure_output: asymptote_values::domain::reports::types::FailureOutput::Unavailable,
        run: Run {
            tool: ToolId("unit".into()),
            status: Status::Failed(RunFailure::TestsFailed {
                failures: vec![
                    TestFailure {
                        classname: TestClass("auth.login".into()),
                        name: TestName("test_bad".into()),
                        location: TestLocation::Line(
                            RepoPath("tests/auth.py".into()),
                            LineNumber(42),
                        ),
                        outcome: TestOutcome::Failure,
                        message: MessageText("expected 200".into()),
                        detail: Tail("assert 401 == 200".into()),
                    },
                    TestFailure {
                        classname: TestClass("auth.token".into()),
                        name: TestName("test_crash".into()),
                        location: TestLocation::Unknown,
                        outcome: TestOutcome::Error,
                        message: MessageText("timeout".into()),
                        detail: Tail::default(),
                    },
                ],
            }),
            inventory: Inventory::Undeclared,
            reported: std::collections::BTreeSet::new(),
        },
        reuse: Reuse::Ran,
    });
    checked
}

/// Checks JSON serialization of `delta_percent`, `tolerance_percent`, and `direction` across all perf finding statuses.
fn perf_json() -> Result<String, Failure> {
    let mut outcome = PerfOutcome::default();
    outcome.regressed.push(Regression {
        record: record(),
        value: Number(120.0),
        tolerance: Percent(5),
        direction: Direction::LowerIsBetter,
    });
    outcome.regressed.push(Regression {
        record: PerfRecord {
            best: Number(0.0),
            ..record()
        },
        value: Number(12.0),
        tolerance: Percent(5),
        direction: Direction::LowerIsBetter,
    });
    outcome.regressed.push(Regression {
        record: PerfRecord {
            best: Number(80.0),
            ..record()
        },
        value: Number(72.0),
        tolerance: Percent(5),
        direction: Direction::HigherIsBetter,
    });
    outcome.improved.push(Improvement {
        record: record(),
        value: Number(70.0),
        direction: Direction::LowerIsBetter,
    });
    outcome.improved.push(Improvement {
        record: PerfRecord {
            best: Number(80.0),
            ..record()
        },
        value: Number(88.0),
        direction: Direction::HigherIsBetter,
    });
    outcome.unseeded.push(Unseeded {
        key: record().key,
        value: Number(50.0),
    });
    outcome.resolved.push(record());
    let json = serde_json::to_value(PerfSchema::from(&outcome)).map_err(|err| err.to_string())?;
    let findings = json["findings"].as_array().ok_or("findings array")?;
    let describe = |item: &serde_json::Value| {
        let status = item["status"].as_str().unwrap_or_default();
        let delta = item
            .get("delta_percent")
            .and_then(serde_json::Value::as_f64)
            .map_or_else(|| "none".to_owned(), |val| format!("{val:.1}"));
        let tol = item
            .get("tolerance_percent")
            .and_then(serde_json::Value::as_u64)
            .map_or_else(|| "none".to_owned(), |val| val.to_string());
        let dir = item
            .get("direction")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("none");
        format!("{status}:{delta}:{tol}:{dir}")
    };
    Ok(findings.iter().map(describe).collect::<Vec<_>>().join("|"))
}

/// Renders Markdown for a product with `higher-is-better` regression and improvement findings.
fn perf_markdown_higher() -> Result<String, Failure> {
    let mut checked = report(Verdict::Changed);
    checked.perf.regressed.push(Regression {
        record: PerfRecord {
            key: PerfKey {
                tool: ToolId("cov".into()),
                benchmark: BenchmarkName("check".into()),
                measure: MeasureName("line-percent".into()),
            },
            best: Number(80.0),
            reasons: vec![Reason("seeded".into())],
        },
        value: Number(72.0),
        tolerance: Percent(5),
        direction: Direction::HigherIsBetter,
    });
    checked.perf.improved.push(Improvement {
        record: PerfRecord {
            key: PerfKey {
                tool: ToolId("cov".into()),
                benchmark: BenchmarkName("check".into()),
                measure: MeasureName("branch-percent".into()),
            },
            best: Number(80.0),
            reasons: vec![Reason("seeded".into())],
        },
        value: Number(88.0),
        direction: Direction::HigherIsBetter,
    });
    let bmf_tools = std::collections::BTreeMap::new();
    let edge = test_edge(crate::output::Format::Markdown, None);
    let (printed, _) = answered(
        Layout::Product,
        &edge,
        asymptote_core::inbound::use_cases::check::types::CheckMode::Run,
        vec![(".".to_owned(), Ok(checked))],
        None,
        &bmf_tools,
    )
    .map_err(|outcome| format!("{outcome:?}"))?;
    Ok(printed.to_string())
}

/// Serializes `failed_fixes` for a report with or without a failed fix command.
fn fix_json(failed: bool) -> Result<String, Failure> {
    let mut checked = report(Verdict::Pass);
    if failed {
        checked.failed_fixes.push(FailedFix {
            tool: ToolId("lint".into()),
            failure: asymptote_values::domain::judgement::types::Failure::Exited {
                code: Code(2),
                stderr: Tail("cannot fix\nthe second line".into()),
            },
        });
    }
    let json = serde_json::to_value(super::CheckReportSchema::from(&checked))
        .map_err(|error| error.to_string())?;
    Ok(json
        .get("failed_fixes")
        .map_or_else(|| "absent".to_owned(), ToString::to_string))
}

/// Formats stderr lines for a single failing exit tool with the given diagnostic tail.
fn said_tail(tail: &str) -> String {
    let mut checked = report(Verdict::Undetermined);
    checked.runs.push(ToolRun {
        failure_output: asymptote_values::domain::reports::types::FailureOutput::Unavailable,
        run: Run {
            tool: ToolId("ci-tests".into()),
            status: Status::Failed(RunFailure::Exited {
                code: Code(1),
                stderr: Tail(tail.into()),
            }),
            inventory: Inventory::Undeclared,
            reported: std::collections::BTreeSet::new(),
        },
        reuse: Reuse::Ran,
    });
    super::said(
        Layout::Product,
        &[super::CheckedSchema {
            path: ".".to_owned(),
            answer: Ok(checked),
        }],
    )
    .join("\n")
}

/// Populates sample SARIF violations (with col, without col, file-only) for `--format github` testing.
fn push_sample_violations(checked: &mut CheckReport) {
    use asymptote_values::domain::violations::types::{
        ColumnNumber, Fingerprinted, Level, LineNumber, MessageText, Place, RepoPath, RuleId,
        Suppression, Violation,
    };
    for (path, place, tool, rule, level, message) in [
        (
            "src/a.rs",
            Place::At(LineNumber(12), ColumnNumber(5)),
            "clippy",
            "clippy::unwrap_used",
            Level::Error,
            "used unwrap",
        ),
        (
            "src/b.rs",
            Place::Line(LineNumber(3)),
            "lint",
            "no-col",
            Level::Warning,
            "missing col",
        ),
        (
            "src/c.rs",
            Place::File,
            "lint",
            "file-only",
            Level::Warning,
            "whole file",
        ),
    ] {
        checked.outcome.new.push(Violation {
            path: RepoPath(path.into()),
            place,
            tool: ToolId(tool.into()),
            rule: RuleId(rule.into()),
            level,
            suppression: Suppression::Unsuppressed,
            message: MessageText(message.into()),
            fingerprint: Fingerprinted::Unknown,
        });
    }
}

/// Populates sample BMF perf outcomes and non-`JUnit` tool failures for `--format github` testing.
fn push_sample_perf_and_failures(checked: &mut CheckReport) {
    use asymptote_values::domain::judgement::types::Problem;
    use asymptote_values::domain::manifest::types::Seconds;
    checked.perf.regressed.push(Regression {
        record: PerfRecord {
            best: Number(520.0),
            ..record()
        },
        value: Number(560.0),
        tolerance: Percent(5),
        direction: Direction::LowerIsBetter,
    });
    checked.perf.regressed.push(Regression {
        record: PerfRecord {
            key: PerfKey {
                tool: ToolId("cov".into()),
                benchmark: BenchmarkName("check".into()),
                measure: MeasureName("line-percent".into()),
            },
            best: Number(80.0),
            reasons: vec![Reason("seeded".into())],
        },
        value: Number(72.0),
        tolerance: Percent(5),
        direction: Direction::HigherIsBetter,
    });
    checked.perf.unseeded.push(Unseeded {
        key: PerfKey {
            tool: ToolId("bench".into()),
            benchmark: BenchmarkName("check".into()),
            measure: MeasureName("cpu-ms".into()),
        },
        value: Number(42.0),
    });
    checked.perf.improved.push(Improvement {
        record: PerfRecord {
            key: PerfKey {
                tool: ToolId("bench".into()),
                benchmark: BenchmarkName("check".into()),
                measure: MeasureName("mem-mb".into()),
            },
            best: Number(100.0),
            reasons: vec![Reason("seeded".into())],
        },
        value: Number(70.0),
        direction: Direction::LowerIsBetter,
    });
    checked.perf.improved.push(Improvement {
        record: PerfRecord {
            key: PerfKey {
                tool: ToolId("cov".into()),
                benchmark: BenchmarkName("check".into()),
                measure: MeasureName("branch-percent".into()),
            },
            best: Number(80.0),
            reasons: vec![Reason("seeded".into())],
        },
        value: Number(88.0),
        direction: Direction::HigherIsBetter,
    });
    for (tool, failure) in [
        (
            "ci-tests",
            RunFailure::Exited {
                code: Code(1),
                stderr: Tail("line 1\nline 2".into()),
            },
        ),
        ("slow", RunFailure::TimedOut { after: Seconds(30) }),
        (
            "sig",
            RunFailure::Signalled {
                stderr: Tail("killed".into()),
            },
        ),
        (
            "bad-sarif",
            RunFailure::Unreadable {
                problem: Problem("invalid json".into()),
                stderr: Tail("near EOF".into()),
            },
        ),
    ] {
        checked.runs.push(ToolRun {
            failure_output: asymptote_values::domain::reports::types::FailureOutput::Unavailable,
            run: Run {
                tool: ToolId(tool.into()),
                status: Status::Failed(failure),
                inventory: Inventory::Undeclared,
                reported: std::collections::BTreeSet::new(),
            },
            reuse: Reuse::Ran,
        });
    }
}

/// Renders `--format github` across SARIF, BMF perf, `JUnit`, and failed tool runs inside a workspace member.
fn github_channels() -> Result<String, Failure> {
    let mut checked = junit_report();
    push_sample_violations(&mut checked);
    push_sample_perf_and_failures(&mut checked);
    let bmf_tools = std::collections::BTreeMap::new();
    let edge = test_edge(crate::output::Format::Github, None);
    let (printed, _) = answered(
        Layout::Workspace,
        &edge,
        asymptote_core::inbound::use_cases::check::types::CheckMode::Run,
        vec![("crates/a".to_owned(), Ok(checked))],
        None,
        &bmf_tools,
    )
    .map_err(|outcome| format!("{outcome:?}"))?;
    Ok(printed.to_string())
}

/// Verifies GitHub property/message escaping, empty-path omission, and Windows backslash normalization.
fn github_escaping() -> Result<String, Failure> {
    use asymptote_values::domain::violations::types::{
        Fingerprinted, Level, LineNumber, MessageText, Place, RepoPath, RuleId, Suppression,
        Violation,
    };
    let mut checked = report(Verdict::Changed);
    checked.outcome.new.push(Violation {
        path: RepoPath("src/a,b:c%d.rs".into()),
        place: Place::Line(LineNumber(7)),
        tool: ToolId("tool:1".into()),
        rule: RuleId("rule,2%3".into()),
        level: Level::Error,
        suppression: Suppression::Unsuppressed,
        message: MessageText("100% fail: a,b\r\nnext".into()),
        fingerprint: Fingerprinted::Unknown,
    });
    checked.outcome.new.push(Violation {
        path: RepoPath(String::new().into()),
        place: Place::File,
        tool: ToolId("tool".into()),
        rule: RuleId("empty-path".into()),
        level: Level::Error,
        suppression: Suppression::Unsuppressed,
        message: MessageText("no file emitted".into()),
        fingerprint: Fingerprinted::Unknown,
    });
    checked.runs.push(ToolRun {
        failure_output: asymptote_values::domain::reports::types::FailureOutput::Unavailable,
        run: Run {
            tool: ToolId("unit".into()),
            status: Status::Failed(RunFailure::TestsFailed {
                failures: vec![TestFailure {
                    classname: TestClass("suite".into()),
                    name: TestName("test_win".into()),
                    location: TestLocation::Line(RepoPath(r".\tests\win.py".into()), LineNumber(9)),
                    outcome: TestOutcome::Failure,
                    message: MessageText("win path".into()),
                    detail: Tail::default(),
                }],
            }),
            inventory: Inventory::Undeclared,
            reported: std::collections::BTreeSet::new(),
        },
        reuse: Reuse::Ran,
    });
    let bmf_tools = std::collections::BTreeMap::new();
    let edge = test_edge(crate::output::Format::Github, None);
    let (printed, _) = answered(
        Layout::Workspace,
        &edge,
        asymptote_core::inbound::use_cases::check::types::CheckMode::Run,
        vec![("crates/a".to_owned(), Ok(checked))],
        None,
        &bmf_tools,
    )
    .map_err(|outcome| format!("{outcome:?}"))?;
    Ok(printed.to_string())
}

/// Verifies `--format github` emits nothing for a clean check.
fn github_clean() -> Result<String, Failure> {
    let bmf_tools = std::collections::BTreeMap::new();
    let edge = test_edge(crate::output::Format::Github, None);
    let (printed, _) = answered(
        Layout::Product,
        &edge,
        asymptote_core::inbound::use_cases::check::types::CheckMode::Run,
        vec![(".".to_owned(), Ok(report(Verdict::Pass)))],
        None,
        &bmf_tools,
    )
    .map_err(|outcome| format!("{outcome:?}"))?;
    Ok(printed.to_string())
}

/// Verifies unseeded, improved-withheld, and resolved perf lines include a non-default `--root`.
fn perf_rooted_hints() -> String {
    let mut outcome = PerfOutcome {
        rewriting: Rewriting::Withheld,
        ..PerfOutcome::default()
    };
    outcome.unseeded.push(Unseeded {
        key: record().key,
        value: Number(120.0),
    });
    outcome
        .improved
        .push(improvement(100.0, 70.0, Direction::LowerIsBetter));
    outcome.resolved.push(record());
    let mut schema = PerfSchema::from(&outcome);
    schema.root_flag = " --root projects/asymptote".to_owned();
    Printed(&schema, false).to_string()
}

/// Verifies `--format github` includes a shell-quoted `--root` in resolved SARIF and perf remediation hints.
fn github_rooted_hints() -> Result<String, Failure> {
    use asymptote_values::domain::judgement::types::{Resolution, Resolved};
    use asymptote_values::domain::operations::types::{Day, Provenance, Record};
    use asymptote_values::domain::violations::types::{
        Fingerprint, Id, Key, Level, MessageText, RepoPath, RuleId, Standing,
    };
    let mut checked = report(Verdict::Changed);
    checked.outcome.resolved.push(Resolved {
        record: Record {
            id: Id("x".into()),
            key: Key {
                tool: ToolId("lint".into()),
                rule: RuleId("r".into()),
                path: RepoPath("src/a.rs".into()),
                level: Level::Warning,
                standing: Standing::Reported,
                fingerprint: Fingerprint(1),
            },
            count: Count(1),
            message: MessageText("old finding".into()),
            since_rev: Provenance::Unknown,
            since: Day("2026-10-28".into()),
            reasons: vec![Reason("why".into())],
        },
        count: Count(1),
        remaining: Count(0),
        resolution: Resolution::NotReported,
    });
    checked.perf.rewriting = Rewriting::Withheld;
    checked.perf.unseeded.push(Unseeded {
        key: record().key,
        value: Number(42.0),
    });
    checked
        .perf
        .improved
        .push(improvement(100.0, 70.0, Direction::LowerIsBetter));
    checked.perf.resolved.push(record());
    let bmf_tools = std::collections::BTreeMap::new();
    let edge = test_edge(crate::output::Format::Github, Some("my proj"));
    let (printed, _) = answered(
        Layout::Product,
        &edge,
        asymptote_core::inbound::use_cases::check::types::CheckMode::Run,
        vec![(".".to_owned(), Ok(checked))],
        None,
        &bmf_tools,
    )
    .map_err(|outcome| format!("{outcome:?}"))?;
    Ok(printed.to_string())
}

/// Verifies `CheckPlanSchema` prints `to run, skipped` footer and exposes `summary` in JSON.
fn plan_summary() -> Result<String, Failure> {
    use asymptote_core::inbound::use_cases::check::types::{
        PlanDecision, PlannedTool, RunReason, SkipReason,
    };
    let entries = vec![
        PlannedTool {
            tool: ToolId("bench".into()),
            decision: PlanDecision::Run(RunReason::Untargeted),
        },
        PlannedTool {
            tool: ToolId("clippy".into()),
            decision: PlanDecision::Skip(SkipReason::OutsideTools),
        },
        PlannedTool {
            tool: ToolId("fmt".into()),
            decision: PlanDecision::Skip(SkipReason::OutsideTools),
        },
    ];
    let schema = super::CheckPlanSchema::from(entries.as_slice());
    let json = serde_json::to_value(&schema).map_err(|error| error.to_string())?;
    let to_run = json["summary"]["to_run"].as_u64().unwrap_or_default();
    let skipped = json["summary"]["skipped"].as_u64().unwrap_or_default();
    Ok(format!("{schema}|{to_run}:{skipped}"))
}

/// Verifies perf-only check omits `0 new, 0 resolved; ` while a mixed SARIF+perf check keeps it.
fn perf_only_vs_mixed() -> Result<String, Failure> {
    let run_of = |id: &str| ToolRun {
        failure_output: asymptote_values::domain::reports::types::FailureOutput::Unavailable,
        run: Run {
            tool: ToolId(id.into()),
            status: Status::Completed,
            inventory: Inventory::Undeclared,
            reported: std::collections::BTreeSet::new(),
        },
        reuse: Reuse::Ran,
    };
    let mut perf_only = report(Verdict::Pass);
    perf_only.runs.push(run_of("bench"));
    perf_only.perf.held = Count(8);

    let mut mixed = report(Verdict::Pass);
    mixed.runs.push(run_of("lint"));
    mixed.runs.push(run_of("bench"));
    mixed.perf.held = Count(8);

    let mut bmf_tools = std::collections::BTreeMap::new();
    let mut product_bmf = std::collections::BTreeSet::new();
    let _: bool = product_bmf.insert(ToolId("bench".into()));
    drop(bmf_tools.insert(".".to_owned(), product_bmf));

    let edge = test_edge(crate::output::Format::Terminal, None);
    let (only_out, _) = answered(
        Layout::Product,
        &edge,
        asymptote_core::inbound::use_cases::check::types::CheckMode::Run,
        vec![(".".to_owned(), Ok(perf_only))],
        None,
        &bmf_tools,
    )
    .map_err(|outcome| format!("{outcome:?}"))?;
    let (mixed_out, _) = answered(
        Layout::Product,
        &edge,
        asymptote_core::inbound::use_cases::check::types::CheckMode::Run,
        vec![(".".to_owned(), Ok(mixed))],
        None,
        &bmf_tools,
    )
    .map_err(|outcome| format!("{outcome:?}"))?;
    Ok(format!("{only_out}|{mixed_out}"))
}

/// Common coordinates for constructing shifted-fingerprint test findings and baseline records.
struct FindingSpec<'a> {
    /// The tool id.
    tool: &'a str,
    /// The rule id.
    rule: &'a str,
    /// The product-relative file path.
    path: &'a str,
    /// The severity level.
    level: asymptote_values::domain::violations::types::Level,
    /// The diagnostic message.
    message: &'a str,
}

/// Builds a resolved baseline record for shifted-fingerprint tests.
fn resolved_entry(
    spec: &FindingSpec<'_>,
    standing: asymptote_values::domain::violations::types::Standing,
    fingerprint: asymptote_values::domain::violations::types::Fingerprint,
    count: u32,
) -> asymptote_values::domain::judgement::types::Resolved {
    use asymptote_values::domain::judgement::types::{Resolution, Resolved};
    use asymptote_values::domain::operations::types::{Day, Provenance, Record};
    use asymptote_values::domain::violations::types::{
        Id, Key, MessageText, RepoPath, RuleId, Standing,
    };
    Resolved {
        record: Record {
            id: Id(format!(
                "{}-{}-{}-{:016x}",
                spec.tool, spec.rule, spec.path, fingerprint.0
            )
            .into()),
            key: Key {
                tool: ToolId(spec.tool.into()),
                rule: RuleId(spec.rule.into()),
                path: RepoPath(spec.path.into()),
                level: spec.level,
                standing,
                fingerprint,
            },
            count: Count(count),
            message: MessageText(spec.message.into()),
            since_rev: Provenance::Unknown,
            since: Day("2026-12-01".into()),
            reasons: match standing {
                Standing::Reported => vec![Reason("baselined".into())],
                Standing::Suppressed => Vec::new(),
            },
        },
        count: Count(count),
        remaining: Count(0),
        resolution: Resolution::NotReported,
    }
}

/// Builds a new line-located violation for shifted-fingerprint tests.
fn new_entry(
    spec: &FindingSpec<'_>,
    line: u32,
    column: u32,
    suppression: asymptote_values::domain::violations::types::Suppression,
    fingerprint: u64,
) -> asymptote_values::domain::violations::types::Violation {
    use asymptote_values::domain::violations::types::{
        ColumnNumber, Fingerprint, Fingerprinted, LineNumber, MessageText, Place, RepoPath, RuleId,
        Violation,
    };
    Violation {
        path: RepoPath(spec.path.into()),
        place: Place::At(LineNumber(line), ColumnNumber(column)),
        tool: ToolId(spec.tool.into()),
        rule: RuleId(spec.rule.into()),
        level: spec.level,
        suppression,
        message: MessageText(spec.message.into()),
        fingerprint: Fingerprinted::Known(Fingerprint(fingerprint)),
    }
}

/// Verifies a shifted `Standing::Suppressed` in-source ignore emits a re-key note without altering JSON.
fn shifted_suppressed_terminal() -> Result<String, Failure> {
    use asymptote_values::domain::violations::types::{
        Fingerprint, Justification, Level, Standing, Suppression,
    };
    let spec = FindingSpec {
        tool: "tastemaker",
        rule: "no-ok-on-result",
        path: "src/use_case.rs",
        level: Level::Error,
        message: "`ok` drops this error",
    };
    let mut checked = report(Verdict::Changed);
    checked.outcome.resolved.push(resolved_entry(
        &spec,
        Standing::Suppressed,
        Fingerprint(0x1111),
        1,
    ));
    checked.outcome.new.push(new_entry(
        &spec,
        1100,
        13,
        Suppression::Suppressed(Justification("packages probe".into())),
        0x2222,
    ));
    let json = serde_json::to_value(super::CheckReportSchema::from(&checked))
        .map_err(|error| error.to_string())?;
    let keys: Vec<&str> = json
        .as_object()
        .map(|object| object.keys().map(String::as_str).collect())
        .unwrap_or_default();
    assert_eq!(
        keys,
        vec!["since", "summary", "suppressed", "tools", "violations"],
        "JSON schema keys stay backwards-compatible"
    );
    let bmf_tools = std::collections::BTreeMap::new();
    let edge = test_edge(crate::output::Format::Terminal, None);
    let (printed, _) = answered(
        Layout::Product,
        &edge,
        asymptote_core::inbound::use_cases::check::types::CheckMode::Run,
        vec![(".".to_owned(), Ok(checked))],
        None,
        &bmf_tools,
    )
    .map_err(|outcome| format!("{outcome:?}"))?;
    Ok(format!("{printed}|json-unchanged"))
}

/// Verifies plural shifted `Standing::Reported` findings propagate `--root` into `up` and `down` hints.
fn shifted_reported_rooted() -> Result<String, Failure> {
    use asymptote_values::domain::violations::types::{Fingerprint, Level, Standing, Suppression};
    let spec = FindingSpec {
        tool: "cargo-clippy",
        rule: "clippy::as_conversions",
        path: "src/a.rs",
        level: Level::Warning,
        message: "casting is discouraged",
    };
    let mut checked = report(Verdict::Changed);
    checked.outcome.resolved.push(resolved_entry(
        &spec,
        Standing::Reported,
        Fingerprint(0x3333),
        2,
    ));
    checked
        .outcome
        .new
        .push(new_entry(&spec, 12, 5, Suppression::Unsuppressed, 0x4444));
    checked
        .outcome
        .new
        .push(new_entry(&spec, 20, 5, Suppression::Unsuppressed, 0x5555));
    let bmf_tools = std::collections::BTreeMap::new();
    let edge = test_edge(crate::output::Format::Terminal, Some("projects/tastemaker"));
    let (printed, _) = answered(
        Layout::Product,
        &edge,
        asymptote_core::inbound::use_cases::check::types::CheckMode::Run,
        vec![(".".to_owned(), Ok(checked))],
        None,
        &bmf_tools,
    )
    .map_err(|outcome| format!("{outcome:?}"))?;
    Ok(printed.to_string())
}

/// Renders `checked` under `format` and optional `--root` for shifted-fingerprint tests.
fn render_checked(
    checked: CheckReport,
    format: crate::output::Format,
    root: Option<&str>,
) -> Result<String, Failure> {
    let bmf_tools = std::collections::BTreeMap::new();
    let edge = test_edge(format, root);
    let (printed, _) = answered(
        Layout::Product,
        &edge,
        asymptote_core::inbound::use_cases::check::types::CheckMode::Run,
        vec![(".".to_owned(), Ok(checked))],
        None,
        &bmf_tools,
    )
    .map_err(|outcome| format!("{outcome:?}"))?;
    Ok(printed.to_string())
}

/// Verifies mismatched path, standing, rule, level, or whole-file pairs never trigger shifted hints.
fn shifted_non_matching() -> Result<String, Failure> {
    use asymptote_values::domain::violations::constants::WHOLE_FILE;
    use asymptote_values::domain::violations::types::{
        Fingerprint, Justification, Level, Standing, Suppression,
    };
    let spec = |rule, path, level| FindingSpec {
        tool: "lint",
        rule,
        path,
        level,
        message: "msg",
    };
    let pairs = [
        (
            spec("r-path", "src/a.rs", Level::Warning),
            Standing::Reported,
            Fingerprint(0x10),
            spec("r-path", "src/b.rs", Level::Warning),
            Suppression::Unsuppressed,
            5_u32,
        ),
        (
            spec("r-standing", "src/same.rs", Level::Error),
            Standing::Suppressed,
            Fingerprint(0x20),
            spec("r-standing", "src/same.rs", Level::Error),
            Suppression::Unsuppressed,
            7_u32,
        ),
        (
            spec("r-old", "src/same.rs", Level::Warning),
            Standing::Reported,
            Fingerprint(0x30),
            spec("r-new", "src/same.rs", Level::Warning),
            Suppression::Unsuppressed,
            8_u32,
        ),
        (
            spec("r-level", "src/same.rs", Level::Warning),
            Standing::Reported,
            Fingerprint(0x40),
            spec("r-level", "src/same.rs", Level::Error),
            Suppression::Unsuppressed,
            9_u32,
        ),
        (
            spec("r-whole", "src/same.rs", Level::Warning),
            Standing::Reported,
            WHOLE_FILE,
            spec("r-whole", "src/same.rs", Level::Warning),
            Suppression::Unsuppressed,
            10_u32,
        ),
        (
            spec("r-ignore-added", "src/same.rs", Level::Error),
            Standing::Reported,
            Fingerprint(0x60),
            spec("r-ignore-added", "src/same.rs", Level::Error),
            Suppression::Suppressed(Justification("reason".into())),
            11_u32,
        ),
    ];
    let mut checked = report(Verdict::Changed);
    for (old_spec, standing, old_fp, new_spec, suppression, line) in pairs {
        checked
            .outcome
            .resolved
            .push(resolved_entry(&old_spec, standing, old_fp, 1));
        checked.outcome.new.push(new_entry(
            &new_spec,
            line,
            1,
            suppression,
            u64::from(line) + 0x100,
        ));
    }
    let terminal_text = render_checked(checked.clone(), crate::output::Format::Terminal, None)?;
    assert!(
        !terminal_text.contains("note:") && !terminal_text.contains("shifted"),
        "terminal must not emit shifted hints for non-matching pairs: {terminal_text}"
    );
    let github_text = render_checked(checked, crate::output::Format::Github, None)?;
    assert!(
        !github_text.contains("shifted"),
        "github format must not emit shifted hints for non-matching pairs: {github_text}"
    );
    Ok("no-shifted-hints".to_owned())
}

/// Verifies `--format github` renders shifted hints with `--root` for both `Reported` and `Suppressed`.
fn shifted_github_rooted() -> Result<String, Failure> {
    use asymptote_values::domain::violations::types::{
        Fingerprint, Justification, Level, Standing, Suppression,
    };
    let reported_spec = FindingSpec {
        tool: "cargo-clippy",
        rule: "clippy::as_conversions",
        path: "src/a.rs",
        level: Level::Warning,
        message: "casting is discouraged",
    };
    let suppressed_spec = FindingSpec {
        tool: "tastemaker",
        rule: "no-ok-on-result",
        path: "src/use_case.rs",
        level: Level::Error,
        message: "`ok` drops this error",
    };
    let mut checked = report(Verdict::Changed);
    checked.outcome.resolved.push(resolved_entry(
        &reported_spec,
        Standing::Reported,
        Fingerprint(0x1001),
        1,
    ));
    checked.outcome.new.push(new_entry(
        &reported_spec,
        12,
        5,
        Suppression::Unsuppressed,
        0x1002,
    ));
    checked.outcome.resolved.push(resolved_entry(
        &suppressed_spec,
        Standing::Suppressed,
        Fingerprint(0x2001),
        1,
    ));
    checked.outcome.new.push(new_entry(
        &suppressed_spec,
        1100,
        13,
        Suppression::Suppressed(Justification("packages probe".into())),
        0x2002,
    ));
    render_checked(
        checked,
        crate::output::Format::Github,
        Some("projects/tastemaker"),
    )
}

/// Verifies `min(new, resolved)` caps the shifted pair count and default-root GitHub output omits `--root`.
fn shifted_min_cap_and_default_github() -> Result<String, Failure> {
    use asymptote_values::domain::violations::types::{Fingerprint, Level, Standing, Suppression};
    let spec = FindingSpec {
        tool: "lint",
        rule: "r",
        path: "src/a.rs",
        level: Level::Warning,
        message: "msg",
    };
    let mut checked = report(Verdict::Changed);
    checked.outcome.resolved.push(resolved_entry(
        &spec,
        Standing::Reported,
        Fingerprint(0x9000),
        1,
    ));
    for (line, fingerprint) in [
        (10_u32, 0x9001_u64),
        (11_u32, 0x9002_u64),
        (12_u32, 0x9003_u64),
    ] {
        checked.outcome.new.push(new_entry(
            &spec,
            line,
            1,
            Suppression::Unsuppressed,
            fingerprint,
        ));
    }
    let terminal = render_checked(checked.clone(), crate::output::Format::Terminal, None)?;
    let github = render_checked(checked, crate::output::Format::Github, None)?;
    Ok(format!("{terminal}|{github}"))
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    run(CASES, Word::Refuses, subject);
}
