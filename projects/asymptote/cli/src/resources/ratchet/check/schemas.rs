// tastemaker-ignore[idiomatic.arch/file-length]: the command spec places one schemas.rs per command, the only file of a command that holds wire shapes and validation, and gives no second one: check's answer is three schema families (the findings, the perf medians, the products of a workspace), and splitting them needs a file role the spec does not have.
//! The shape of the data this command does not control: its arguments become the service's request, and the service's
//! report becomes the answer printed: one compiler-style line per violation, `path:line:column: tool/rule: message`,
//! sorted by path and line, then the summary; JSON of the same fields; or the SARIF log the service wrote. Each
//! refusal of a conversion is a `<Name>SchemaError`.

use asymptote_values::domain::judgement::constants::ACCEPTED;

/// The status of a record some of whose violations no longer occur.
const RESOLVED: &str = asymptote_values::domain::judgement::constants::RESOLVED;
use asymptote_core::inbound::use_cases::check::errors::CheckError;
use asymptote_core::inbound::use_cases::check::types::{
    Against, CheckMode, CheckReport, CheckRequest, Concurrency, Fixing, PlanDecision, PlannedTool,
    Reuse, RunReason, SkipReason,
};
use asymptote_core::outbound::manifest::types::HookTable;
use asymptote_values::domain::judgement::types::{
    Failure, Judgement as Judged, StaleReason, Status, TestFailure, TestLocation, TestOutcome,
    Verdict,
};
use asymptote_values::domain::manifest::service::{groups, hooked, mapped};
use asymptote_values::domain::manifest::types::{
    Direction, Group, Groups, HookWord, Jobs, Layout, Percent,
};
use asymptote_values::domain::operations::types::{
    BenchmarkName, MeasureName, Number, PerfKey, Revision,
};
use asymptote_values::domain::perf::service::threshold;
use asymptote_values::domain::perf::types::{PerfOutcome, Rewriting};
use asymptote_values::domain::violations::constants::WHOLE_FILE;
use asymptote_values::domain::violations::service::{standing, word};
use asymptote_values::domain::violations::types::{
    Fingerprinted, Justification, Place, Standing, Suppression, ToolId,
};

use crate::outcome::Outcome;
use crate::output::Format;
use crate::output::schemas::{
    AnswerSchema, MemberSchema, ViolationSchema, WorkspaceSchema, place, prefixed, record,
    violation,
};

/// Why the arguments were refused.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum CheckSchemaError {
    /// `--diff` names nothing.
    #[error("`--diff` names no revision")]
    EmptySince,
    /// `--fix` under `--dry-run`: a fix command rewrites files, which a dry run writes none of.
    #[error("`--fix` cannot be previewed with `--dry-run`: a tool's fix command rewrites files")]
    FixDryRun,
    /// A fix in a private staged checkout would be discarded.
    #[error("a staged check cannot apply --fix to your working tree")]
    StagedFix,
    /// Pre-commit already supplies the staged path source and executes on an isolated snapshot.
    #[error(
        "pre-commit supplies --diff staged and cannot be combined with another path source or --fix"
    )]
    PreCommitPaths,
    /// A `--hook` names a hook the root's `[hooks]` does not map.
    #[error("`--hook {given}` is not mapped in the root asymptote.toml: {}", maps(.given, .mapped))]
    Hook {
        /// What was given.
        given: String,
        /// The hooks it maps.
        mapped: String,
    },
    /// A SARIF log is one product's: a workspace has no one log.
    #[error("`--format sarif` is one log of one product: a workspace root runs several")]
    WorkspaceSarif,
    /// A `--groups` names a group no tool of the products run declares.
    #[error("`--groups {group}` names a group no tool declares: {}", declares(.declared))]
    UnknownGroup {
        /// The group named.
        group: String,
        /// The groups the tools declare, comma separated.
        declared: String,
    },
    /// A `--tool` names a tool id no manifest of the products run declares.
    #[error("`--tool {tool}` names a tool no manifest declares: {}", declares_tools(.declared))]
    UnknownTool {
        /// The tool named.
        tool: String,
        /// The tools the manifests declare, comma separated.
        declared: String,
    },
    /// `--jobs` is zero, so no tool could ever run.
    #[error("`--jobs` is a positive number of concurrent tools, not 0")]
    ZeroJobs,
}

/// The groups the tools declare, said for a refused `--groups`.
fn declares(declared: &str) -> String {
    if declared.is_empty() {
        "no tool declares one".to_owned()
    } else {
        format!("they declare {declared}")
    }
}

/// The tools the manifests declare, said for a refused `--tool`.
fn declares_tools(declared: &str) -> String {
    if declared.is_empty() {
        "no tool is declared".to_owned()
    } else {
        format!("they declare {declared}")
    }
}

/// What the root `[hooks]` maps, said for a refused `--hook given`: the hooks it maps, or that it maps none and how to map one.
fn maps(given: &str, mapped: &str) -> String {
    if mapped.is_empty() {
        format!("asymptote.toml maps no git hooks; add [hooks] {given} = [\"<group>\"]")
    } else {
        format!("it maps {mapped}")
    }
}

/// What the user does next about a command line the schemas refuse.
impl crate::outcome::remedy::Remedy for CheckSchemaError {
    fn next(&self) -> crate::outcome::remedy::Next {
        match self {
            Self::EmptySince => crate::outcome::remedy::Next::Fix(
                "name the revision to compare with: `--diff origin/main`".to_owned(),
            ),
            Self::FixDryRun => crate::outcome::remedy::Next::Fix(
                "run `asymptote check --fix` to apply the fixes, or `asymptote check --dry-run` to preview the check".to_owned(),
            ),
            Self::StagedFix => crate::outcome::remedy::Next::Fix("run `asymptote check --fix` on the working tree".to_owned()),
            Self::PreCommitPaths => crate::outcome::remedy::Next::Fix(
                "run `asymptote check --hook pre-commit` for the staged snapshot".to_owned(),
            ),
            Self::Hook { given, mapped } if mapped.is_empty() => crate::outcome::remedy::Next::Fix(format!(
                "map it in the root asymptote.toml: `[hooks] {given} = [\"<group>\"]`"
            )),
            Self::Hook { mapped, .. } => crate::outcome::remedy::Next::Fix(format!(
                "name a hook the root asymptote.toml maps ({mapped}), or map it in `[hooks]`"
            )),
            Self::WorkspaceSarif => crate::outcome::remedy::Next::Fix(
                "run inside a member for its SARIF log, or print the workspace with `--format json`".to_owned(),
            ),
            Self::UnknownGroup { declared, .. } => crate::outcome::remedy::Next::Fix(format!(
                "name a group a tool's `groups` declares ({}), or none to run every tool",
                declares(declared)
            )),
            Self::UnknownTool { declared, .. } => crate::outcome::remedy::Next::Fix(format!(
                "name a tool declared in asymptote.toml ({}), or omit `--tool` to run every selected tool",
                declares_tools(declared)
            )),
            Self::ZeroJobs => crate::outcome::remedy::Next::Fix(
                "pass `--jobs 1` for serial execution or a larger count such as `--jobs 4`"
                    .to_owned(),
            ),
        }
    }
}

/// The arguments as the command line gives them, offered to the conversion.
struct CheckArgumentsSchema<'a> {
    /// Git comparison source parsed by clap.
    diff: Option<String>,
    /// Positional filenames or Git globs supplied from the invoking directory.
    files: Vec<std::path::PathBuf>,
    /// Optional hook supplying group selection.
    hook: Option<&'a str>,
    /// Whether the tools should apply fixes.
    fix: bool,
    /// Requested group labels.
    groups: Vec<String>,
    /// Requested tool ids.
    tool: Vec<String>,
    /// Where the command runs, and how.
    edge: &'a crate::edge::Edge,
}

impl TryFrom<CheckArgumentsSchema<'_>> for CheckRequest {
    type Error = CheckSchemaError;

    fn try_from(schema: CheckArgumentsSchema<'_>) -> Result<Self, Self::Error> {
        let edge = schema.edge;
        let words: Vec<Group> = schema
            .groups
            .iter()
            .map(|word| Group(word.as_str().into()))
            .collect();
        if schema.fix && edge.writing == asymptote_core::domain::ratchet::types::Writing::DryRun {
            return Err(CheckSchemaError::FixDryRun);
        }
        let mut against = match schema.diff.as_deref() {
            Some("staged") if schema.fix => return Err(CheckSchemaError::StagedFix),
            Some("staged") => Against::Staged,
            Some("working-tree") => Against::WorkingTree,
            None if !schema.files.is_empty() => Against::Files(
                schema
                    .files
                    .into_iter()
                    .map(|path| std::path::Path::new(edge.here.0.as_ref()).join(path))
                    .collect(),
            ),
            None => Against::Lock,
            Some(since) if since.trim().is_empty() => return Err(CheckSchemaError::EmptySince),
            Some(since) => Against::Since(Revision(since.into())),
        };
        if schema.hook == Some(asymptote_values::domain::manifest::constants::DEFAULT_HOOK) {
            if against != Against::Lock || schema.fix {
                return Err(CheckSchemaError::PreCommitPaths);
            }
            against = Against::Staged;
        }
        Ok(Self {
            start: edge.start.clone(),
            against,
            fixing: if schema.fix {
                Fixing::Fix
            } else {
                Fixing::Report
            },
            groups: groups(&words),
            tools: schema
                .tool
                .into_iter()
                .map(|tool| ToolId(tool.into()))
                .collect(),
            writing: edge.writing,
            mode: CheckMode::Run,
            jobs: Concurrency::Manifest,
        })
    }
}

/// `request` run for the groups the hook `word` is mapped to in `table`; as it is when no hook is asked for.
///
/// # Errors
///
/// `Hook` when the table does not map it.
pub(super) fn hooked_request(
    request: CheckRequest,
    word: Option<&str>,
    table: Option<&HookTable>,
) -> Result<CheckRequest, CheckSchemaError> {
    let (Some(word), Some(table)) = (word, table) else {
        return Ok(request);
    };
    let selected =
        hooked(&table.0, &HookWord(word.into())).ok_or_else(|| CheckSchemaError::Hook {
            given: word.to_owned(),
            mapped: mapped(&table.0).0.to_string(),
        })?;
    Ok(CheckRequest {
        against: if request.against == Against::Lock
            && word == asymptote_values::domain::manifest::constants::DEFAULT_HOOK
        {
            Against::Staged
        } else {
            request.against
        },
        groups: selected,
        ..request
    })
}

/// Refuses a `--groups` or `--tool` naming a label or id none of the workspace's manifests declare: a typo would
/// otherwise run nothing and pass. A `--hook`'s groups were held to the whole workspace's by the root's table, so they
/// are not held again here.
///
/// # Errors
///
/// `UnknownGroup` naming the first undeclared group, or `UnknownTool` naming the first undeclared tool id.
pub(super) fn known(
    request: &CheckRequest,
    hook: Option<&str>,
    declared_groups: &[Group],
    declared_tools: &[ToolId],
) -> Result<(), CheckSchemaError> {
    if let (None, Groups::Only(named)) = (hook, &request.groups)
        && let Some(unknown) = named.iter().find(|group| !declared_groups.contains(group))
    {
        let mut listed: Vec<&str> = declared_groups.iter().map(|group| &*group.0).collect();
        listed.sort_unstable();
        listed.dedup();
        return Err(CheckSchemaError::UnknownGroup {
            group: unknown.0.to_string(),
            declared: listed.join(", "),
        });
    }
    if let Some(unknown) = request
        .tools
        .iter()
        .find(|tool| !declared_tools.contains(tool))
    {
        let mut listed: Vec<&str> = declared_tools.iter().map(|tool| &*tool.0).collect();
        listed.sort_unstable();
        listed.dedup();
        return Err(CheckSchemaError::UnknownTool {
            tool: unknown.0.to_string(),
            declared: listed.join(", "),
        });
    }
    Ok(())
}

/// Refuses a SARIF log of a workspace during a normal check; `--plan` falls back to plain text cleanly.
///
/// # Errors
///
/// `WorkspaceSarif` when `format` is SARIF, `mode` is `Run`, and the products are several.
pub(super) fn layout(
    layout: Layout,
    format: Format,
    mode: CheckMode,
) -> Result<(), CheckSchemaError> {
    if mode == CheckMode::Run && layout == Layout::Workspace && format == Format::Sarif {
        return Err(CheckSchemaError::WorkspaceSarif);
    }
    Ok(())
}

/// The service's request for the arguments.
///
/// # Errors
///
/// `EmptySince` for a `--diff` that names nothing; `FixDryRun` for a `--fix` under `--dry-run`.
pub(super) fn request(
    diff: Option<String>,
    files: Vec<std::path::PathBuf>,
    hook: Option<&str>,
    fix: bool,
    groups: Vec<String>,
    tool: Vec<String>,
    edge: &crate::edge::Edge,
) -> Result<CheckRequest, CheckSchemaError> {
    CheckArgumentsSchema {
        diff,
        files,
        hook,
        fix,
        groups,
        tool,
        edge,
    }
    .try_into()
}

/// Switches `request` into `CheckMode::Plan` when `plan` is set.
pub(super) fn planned(request: CheckRequest, plan: bool) -> CheckRequest {
    CheckRequest {
        mode: if plan { CheckMode::Plan } else { request.mode },
        ..request
    }
}

/// Applies a `--jobs` override to `request`, refusing 0.
///
/// # Errors
///
/// `ZeroJobs` when `jobs` is `Some(0)`.
pub(super) fn with_jobs(
    request: CheckRequest,
    jobs: Option<u32>,
) -> Result<CheckRequest, CheckSchemaError> {
    let concurrency = match jobs {
        None => request.jobs,
        Some(0) => return Err(CheckSchemaError::ZeroJobs),
        Some(count) => Concurrency::Override(Jobs(count)),
    };
    Ok(CheckRequest {
        jobs: concurrency,
        ..request
    })
}

/// A violation an in-source ignore suppresses, as JSON reads it: the violation, and the ignore's reason.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
pub(super) struct SuppressedSchema {
    /// The violation.
    #[serde(flatten)]
    pub finding: ViolationSchema,
    /// Why the ignore suppresses it, as it says; empty where it says nothing.
    pub reason: String,
}

/// A record that cannot be judged, as JSON reads it: the record, and why.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
pub(super) struct UnjudgedSchema {
    /// The record the lock accepts.
    #[serde(flatten)]
    pub record: ViolationSchema,
    /// Why: `tool-not-run`, `tool-failed` or `rule-not-evaluated`.
    pub why: String,
}

/// One failing or erroring test case from a `JUnit` report, as JSON reads it.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub(super) struct TestFailureSchema {
    /// The test case's classname, when present.
    #[serde(skip_serializing_if = "Option::is_none")]
    classname: Option<String>,
    /// The test case's name.
    name: String,
    /// The source file, when present.
    #[serde(skip_serializing_if = "Option::is_none")]
    file: Option<String>,
    /// The one-based line number, when present.
    #[serde(skip_serializing_if = "Option::is_none")]
    line: Option<u32>,
    /// `failure` or `error`.
    outcome: String,
    /// The summary message, when present.
    #[serde(skip_serializing_if = "Option::is_none")]
    message: Option<String>,
    /// The bounded failure body tail, when present.
    #[serde(skip_serializing_if = "Option::is_none")]
    detail: Option<String>,
}

impl From<&TestFailure> for TestFailureSchema {
    fn from(failure: &TestFailure) -> Self {
        let non_empty = |text: &str| (!text.is_empty()).then(|| text.to_owned());
        let (file, line) = match &failure.location {
            TestLocation::Unknown => (None, None),
            TestLocation::File(path) => (Some(path.0.to_string()), None),
            TestLocation::Line(path, number) => (Some(path.0.to_string()), Some(number.0)),
        };
        Self {
            classname: non_empty(&failure.classname.0),
            name: failure.name.0.to_string(),
            file,
            line,
            outcome: match failure.outcome {
                TestOutcome::Failure => "failure",
                TestOutcome::Error => "error",
            }
            .to_owned(),
            message: non_empty(&failure.message.0),
            detail: non_empty(&failure.detail.0),
        }
    }
}

/// How a run ended when it failed, as JSON reads it.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub(super) struct FailureSchema {
    /// `exited`, `signalled`, `timed-out`, `unstartable`, `unreadable`, or `tests-failed`.
    pub ended: String,
    /// The exit code, for `exited`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<i32>,
    /// The timeout, for `timed-out`.
    #[serde(skip_serializing_if = "Option::is_none")]
    // tastemaker-ignore[idiomatic.arch/pub-item-unreferenced-elsewhere]: a field of the printed wire shape: serde reads it, and the shape keeps one visibility for every field (clippy::partial_pub_fields)
    pub after_seconds: Option<u64>,
    /// What it last said, or why it could not start or be read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub said: Option<String>,
}

/// Full failure streams, or an explicit lack of retained output for older records.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "availability", rename_all = "kebab-case")]
pub(super) enum FailureOutputSchema {
    /// No capture was retained; this is not an observed empty stream.
    Unavailable,
    /// Exact streams from a failed completion.
    Captured {
        /// Complete standard output.
        stdout: String,
        /// Complete standard error.
        stderr: String,
        /// Command and input fingerprint; absent when inputs could not be stamped.
        inputs_digest: Option<String>,
    },
}

impl From<&asymptote_values::domain::reports::types::FailureOutput> for FailureOutputSchema {
    fn from(output: &asymptote_values::domain::reports::types::FailureOutput) -> Self {
        use asymptote_values::domain::reports::types::{FailureOutput, Stamped};
        match output {
            FailureOutput::Unavailable => Self::Unavailable,
            FailureOutput::Captured {
                stdout,
                stderr,
                inputs,
            } => Self::Captured {
                stdout: stdout.0.to_string(),
                stderr: stderr.0.to_string(),
                inputs_digest: match inputs {
                    Stamped::Digested(digest) => Some(digest.0.to_string()),
                    Stamped::Unstamped => None,
                },
            },
        }
    }
}

/// One tool's run as JSON reads it.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub(super) struct ToolSchema {
    /// Full streams for failed runs, absent for successful runs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diagnostics: Option<FailureOutputSchema>,
    /// The tool.
    pub id: String,
    /// Always false for a check run by 0.2.0: each selected tool executes.
    pub reused: bool,
    /// How it failed; absent when it completed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<FailureSchema>,
    /// Failing test cases from a `JUnit` report; absent for other tools or passing runs.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub test_failures: Vec<TestFailureSchema>,
}

/// A fix command that did not succeed, as JSON reads it.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub(super) struct FailedFixSchema {
    /// The tool whose fix it was.
    pub tool: String,
    /// How it failed.
    pub error: FailureSchema,
}

/// The counts.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub(super) struct SummarySchema {
    /// New violations: introduced since `--diff`'s revision, when it is given.
    pub new: usize,
    /// Records some of whose violations no longer occur.
    pub resolved: usize,
    /// Violations the baseline accepts.
    pub accepted: usize,
    /// Records that cannot be judged.
    pub unjudged: usize,
}

/// What `check` prints.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub(super) struct CheckReportSchema {
    /// Each tool's run.
    pub tools: Vec<ToolSchema>,
    /// Each violation, new, resolved and accepted, sorted by path and line: an in-source ignore's are in `suppressed`.
    pub violations: Vec<ViolationSchema>,
    /// Each violation an in-source ignore suppresses, new, resolved and accepted, with the ignore's reason.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub suppressed: Vec<SuppressedSchema>,
    /// Each record that cannot be judged, and why.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unjudged: Vec<UnjudgedSchema>,
    /// The revision `--diff` named.
    pub since: Option<String>,
    /// The counts.
    pub summary: SummarySchema,
    /// What the tools measured, against the lock's perf records; absent from a run that measured nothing, so the answer of a
    /// product with no perf tool is what it was before there were any.
    #[serde(skip_serializing_if = "PerfSchema::silent")]
    pub perf: PerfSchema,
    /// The fix commands of `--fix` that did not succeed; absent when none failed, so an answer without one is what it
    /// was before.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub failed_fixes: Vec<FailedFixSchema>,
    /// The SARIF log, under `--format sarif`.
    #[serde(skip)]
    pub sarif: Option<String>,
    /// True when every executed tool was a BMF perf tool and no findings or unjudged records exist, so empty SARIF
    /// counters are omitted from the terminal/markdown summary line.
    #[serde(skip)]
    pub perf_only: bool,
    /// Shifted line-fingerprint pairs derived once from typed judgement data for terminal and GitHub hints.
    #[serde(skip)]
    pub shifted: ShiftedSchema,
}

/// Formats a test case identifier from its classname and name.
fn test_identifier(failure: &TestFailure) -> String {
    match (failure.classname.0.is_empty(), failure.name.0.is_empty()) {
        (false, false) => format!("{}::{}", failure.classname.0, failure.name.0),
        (true, false) => failure.name.0.to_string(),
        (false, true) => failure.classname.0.to_string(),
        (true, true) => "(unnamed test)".to_owned(),
    }
}

/// Formats actionable terminal lines for a tool's failing `JUnit` test cases.
fn test_failure_lines(tool: &str, failures: &[TestFailure]) -> Vec<String> {
    if failures.is_empty() {
        return vec![format!("{tool}: failed: tests failed")];
    }
    let mut lines = Vec::new();
    for item in failures {
        let ident = test_identifier(item);
        let summary = if item.message.0.is_empty() {
            match item.outcome {
                TestOutcome::Failure => "test failed",
                TestOutcome::Error => "test errored",
            }
        } else {
            &item.message.0
        };
        let headline = match &item.location {
            TestLocation::Line(path, line) => {
                format!("{}:{}: {tool}: {ident}: {summary}", path.0, line.0)
            }
            TestLocation::File(path) => format!("{}: {tool}: {ident}: {summary}", path.0),
            TestLocation::Unknown => format!("{tool}: {ident}: {summary}"),
        };
        lines.push(headline);
        if !item.detail.0.is_empty() && item.detail.0.trim() != item.message.0.trim() {
            for detail_line in item.detail.0.lines() {
                lines.push(format!("  {detail_line}"));
            }
        }
    }
    lines
}

/// Compact summary of failing test cases for JSON `said` and fallback strings.
fn test_failure_summary(failures: &[TestFailure]) -> String {
    if failures.is_empty() {
        "tests failed".to_owned()
    } else if failures.len() == 1_usize {
        "1 test failed".to_owned()
    } else {
        format!("{} tests failed", failures.len())
    }
}

/// Why a tool failed, said for the user.
fn failure(failure: &Failure) -> String {
    let said = |stderr: &str| {
        if stderr.is_empty() {
            String::new()
        } else {
            format!(": {stderr}")
        }
    };
    match failure {
        Failure::Exited { code, stderr } => format!("exited {}{}", code.0, said(&stderr.0)),
        Failure::Signalled { stderr } => format!("a signal ended it{}", said(&stderr.0)),
        Failure::TimedOut { after } => format!("ran past its timeout of {} s", after.0),
        Failure::Unstartable(problem) => format!("could not start: {}", problem.0),
        Failure::Unreadable { problem, stderr } => format!("{}{}", problem.0, said(&stderr.0)),
        Failure::TestsFailed { failures } => test_failure_summary(failures),
    }
}

/// How a fix failed, said for the user: the first line it wrote to stderr stands for what it said.
fn fix_failure(failure: &Failure) -> String {
    let said = |stderr: &str| {
        stderr
            .lines()
            .next()
            .map_or_else(String::new, |first| format!(": {first}"))
    };
    match failure {
        Failure::Exited { code, stderr } => format!("fix exited {}{}", code.0, said(&stderr.0)),
        Failure::Signalled { stderr } => format!("fix was ended by a signal{}", said(&stderr.0)),
        Failure::TimedOut { after } => format!("fix timed out after {} s", after.0),
        Failure::Unstartable(problem) => format!("fix could not start: {}", problem.0),
        Failure::Unreadable { problem, .. } => format!("fix could not be read: {}", problem.0),
        Failure::TestsFailed { failures } => format!("fix {}", test_failure_summary(failures)),
    }
}

/// How a run ended, as JSON reads it.
fn failure_schema(failure: &Failure) -> FailureSchema {
    let said = |text: &str| (!text.is_empty()).then(|| text.to_owned());
    let (ended, code, after_seconds, words) = match failure {
        Failure::Exited { code, stderr } => ("exited", Some(code.0), None, said(&stderr.0)),
        Failure::Signalled { stderr } => ("signalled", None, None, said(&stderr.0)),
        Failure::TimedOut { after } => ("timed-out", None, Some(after.0), None),
        Failure::Unstartable(problem) => ("unstartable", None, None, said(&problem.0)),
        Failure::Unreadable { problem, .. } => ("unreadable", None, None, said(&problem.0)),
        Failure::TestsFailed { failures } => (
            "tests-failed",
            None,
            None,
            Some(test_failure_summary(failures)),
        ),
    };
    FailureSchema {
        ended: ended.to_owned(),
        code,
        after_seconds,
        said: words,
    }
}

/// Every violation the judgement names, new, resolved and accepted, as JSON reads them: those no ignore suppresses,
/// then those an in-source ignore does, with its reason.
fn violations(outcome: &Judged) -> (Vec<ViolationSchema>, Vec<SuppressedSchema>) {
    let mut all: Vec<(ViolationSchema, &Suppression)> = outcome
        .new
        .iter()
        .map(|found| (violation(found, "new"), &found.suppression))
        .chain(
            outcome
                .accepted
                .iter()
                .map(|found| (violation(found, ACCEPTED), &found.suppression)),
        )
        .collect();
    // The lock keeps no reason for a suppressed record: the ignore beside the code that was fixed had it.
    let unsaid = Suppression::Suppressed(Justification::default());
    for resolved in &outcome.resolved {
        let key = &resolved.record.key;
        let schema = ViolationSchema {
            count: Some(resolved.count.0),
            remaining: Some(resolved.remaining.0),
            ..record(&resolved.record, RESOLVED)
        };
        all.push((
            schema,
            match key.standing {
                Standing::Reported => &Suppression::Unsuppressed,
                Standing::Suppressed => &unsaid,
            },
        ));
    }
    all.sort_by(|left, right| {
        (&left.0.path, left.0.line, left.0.column).cmp(&(
            &right.0.path,
            right.0.line,
            right.0.column,
        ))
    });
    let mut reported = Vec::new();
    let mut suppressed = Vec::new();
    for (finding, suppression) in all {
        match suppression {
            Suppression::Unsuppressed => reported.push(finding),
            Suppression::Suppressed(why) => suppressed.push(SuppressedSchema {
                finding,
                reason: why.0.to_string(),
            }),
        }
    }
    (reported, suppressed)
}

/// Every record the judgement cannot judge, as JSON reads them.
fn unjudged(outcome: &Judged) -> Vec<UnjudgedSchema> {
    outcome
        .stale
        .iter()
        .map(|stale| UnjudgedSchema {
            record: record(&stale.record, ACCEPTED),
            why: match stale.reason {
                StaleReason::ToolNotRun => "tool-not-run",
                StaleReason::ToolFailed => "tool-failed",
                StaleReason::RuleNotEvaluated => "rule-not-evaluated",
            }
            .to_owned(),
        })
        .collect()
}

/// Fingerprint-independent identity of a shifted finding: tool, rule, file, severity, and standing.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct ShiftKeySchema {
    /// The tool.
    tool: String,
    /// The rule.
    rule: String,
    /// The product-relative file path.
    path: String,
    /// The severity word.
    level: String,
    /// Whether an in-source ignore suppresses it.
    standing: Standing,
}

/// Shifted line-fingerprint summary derived once from typed judgement data.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct ShiftedSchema {
    /// Exact `(key, formatted_fingerprint)` pairs that participated in a typed shifted-fingerprint match.
    entries: std::collections::BTreeSet<(ShiftKeySchema, String)>,
    /// Shifted pair count (`min(new, resolved)` per key) for `Standing::Suppressed` findings.
    suppressed_pairs: usize,
    /// Shifted pair count (`min(new, resolved)` per key) for `Standing::Reported` findings.
    reported_pairs: usize,
}

/// Builds a [`ShiftKeySchema`] from a rendered finding row and its standing.
fn row_shift_key(row: &ViolationSchema, standing: Standing) -> ShiftKeySchema {
    ShiftKeySchema {
        tool: row.tool.clone(),
        rule: row.rule.clone(),
        path: row.path.clone(),
        level: row.level.clone(),
        standing,
    }
}

/// Derives likely shifted line-fingerprint pairs once from typed judgement data (`Place`, `Fingerprinted`, `Standing`,
/// and `WHOLE_FILE`), avoiding string-based re-parsing of rendered rows.
fn shifted_from_judged(judged: &Judged) -> ShiftedSchema {
    let mut new_entries: std::collections::BTreeMap<ShiftKeySchema, (usize, Vec<String>)> =
        std::collections::BTreeMap::new();
    for found in &judged.new {
        let (Place::Line(_) | Place::At(..), Fingerprinted::Known(print)) =
            (found.place, found.fingerprint)
        else {
            continue;
        };
        if print == WHOLE_FILE {
            continue;
        }
        let key = ShiftKeySchema {
            tool: found.tool.0.to_string(),
            rule: found.rule.0.to_string(),
            path: found.path.0.to_string(),
            level: word(found.level).0.to_owned(),
            standing: standing(&found.suppression),
        };
        let entry = new_entries.entry(key).or_insert((0_usize, Vec::new()));
        entry.0 += 1_usize;
        entry.1.push(crate::output::schemas::fingerprint(print));
    }
    let mut resolved_entries: std::collections::BTreeMap<ShiftKeySchema, (usize, Vec<String>)> =
        std::collections::BTreeMap::new();
    for resolved in &judged.resolved {
        let record_key = &resolved.record.key;
        if record_key.fingerprint == WHOLE_FILE {
            continue;
        }
        let key = ShiftKeySchema {
            tool: record_key.tool.0.to_string(),
            rule: record_key.rule.0.to_string(),
            path: record_key.path.0.to_string(),
            level: word(record_key.level).0.to_owned(),
            standing: record_key.standing,
        };
        let count = usize::try_from(resolved.count.0).unwrap_or(usize::MAX);
        let entry = resolved_entries.entry(key).or_insert((0_usize, Vec::new()));
        entry.0 += count;
        entry
            .1
            .push(crate::output::schemas::fingerprint(record_key.fingerprint));
    }
    let mut entries = std::collections::BTreeSet::new();
    let mut suppressed_pairs = 0_usize;
    let mut reported_pairs = 0_usize;
    for (key, (new_total, new_prints)) in new_entries {
        let Some((resolved_total, resolved_prints)) = resolved_entries.remove(&key) else {
            continue;
        };
        let matched = new_total.min(resolved_total);
        if matched == 0_usize {
            continue;
        }
        match key.standing {
            Standing::Suppressed => suppressed_pairs += matched,
            Standing::Reported => reported_pairs += matched,
        }
        for print in new_prints.into_iter().chain(resolved_prints) {
            let _inserted = entries.insert((key.clone(), print));
        }
    }
    ShiftedSchema {
        entries,
        suppressed_pairs,
        reported_pairs,
    }
}

/// Whether `row` of `standing` participated in a typed shifted-fingerprint pair in `shifted`.
fn is_shifted_row(row: &ViolationSchema, standing: Standing, shifted: &ShiftedSchema) -> bool {
    row.fingerprint.as_ref().is_some_and(|print| {
        shifted
            .entries
            .contains(&(row_shift_key(row, standing), print.clone()))
    })
}

/// Writes shifted-fingerprint hints for human-readable `check` output, propagating any non-default `--root`.
fn write_shifted_notes(
    formatter: &mut std::fmt::Formatter<'_>,
    shifted: &ShiftedSchema,
    root_flag: &str,
) -> std::fmt::Result {
    if shifted.suppressed_pairs > 0_usize {
        let (noun, pronoun) = if shifted.suppressed_pairs == 1_usize {
            ("in-source ignore", "it")
        } else {
            ("in-source ignores", "them")
        };
        writeln!(
            formatter,
            "note: {} {noun} likely shifted line fingerprint (line text, inline comment, or enclosing item changed); run `asymptote down{root_flag}` to re-key {pronoun}",
            shifted.suppressed_pairs
        )?;
    }
    if shifted.reported_pairs > 0_usize {
        let (noun, pronoun, lines_noun) = if shifted.reported_pairs == 1_usize {
            ("baselined finding", "it", "the baselined line")
        } else {
            ("baselined findings", "them", "the baselined lines")
        };
        writeln!(
            formatter,
            "note: {} {noun} likely shifted line fingerprint (line text, wrapping, or enclosing item changed); fix {pronoun}, keep {lines_noun} unchanged, or re-baseline with `asymptote up{root_flag} --reason <why>` and `asymptote down{root_flag}`",
            shifted.reported_pairs
        )?;
    }
    Ok(())
}

impl std::fmt::Display for CheckReportSchema {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // A SARIF log was written only because `--format sarif` asked for it: it is the whole answer then.
        if let Some(sarif) = &self.sarif {
            return f.write_str(sarif);
        }
        // A tool that failed is said on stderr, in every format (`said`), and not again here.
        let ignored = self.suppressed.iter().map(|each| (&each.finding, true));
        let shown = self
            .violations
            .iter()
            .map(|found| (found, false))
            .chain(ignored);
        for (found, suppressed) in shown.filter(|(found, _)| found.status != ACCEPTED) {
            let place = place(found);
            let note = match (found.status.as_str(), suppressed) {
                (RESOLVED, _) => " (resolved)",
                (_, true) => " (an in-source ignore)",
                _ => "",
            };
            writeln!(
                f,
                "{place}: {}/{}: {}{note}",
                found.tool, found.rule, found.message
            )?;
        }
        write_shifted_notes(f, &self.shifted, &self.perf.root_flag)?;
        self.perf.lines(f)?;
        let summary = &self.summary;
        if self.perf_only
            && self.perf.spoke()
            && summary.new == 0
            && summary.resolved == 0
            && summary.unjudged == 0
        {
            self.perf.standalone_counts(f)?;
            return writeln!(f);
        }
        match &self.since {
            Some(since) => write!(
                f,
                "{} introduced since {since}, {} resolved",
                summary.new, summary.resolved
            )?,
            None => write!(f, "{} new, {} resolved", summary.new, summary.resolved)?,
        }
        if summary.unjudged > 0 {
            write!(
                f,
                ", {} unjudged: a tool did not run, or a rule was not evaluated",
                summary.unjudged
            )?;
        }
        if self.perf.spoke() {
            self.perf.counts(f)?;
        }
        writeln!(f)
    }
}

/// The answer printed for the service's report, and the outcome it ends the command as: a failure when something is
/// new or resolved, an error when a tool failed.
pub(super) fn answer(report: &CheckReport) -> (CheckReportSchema, Outcome) {
    let outcome = match report.verdict {
        Verdict::Pass => Outcome::Success,
        Verdict::Changed => Outcome::Failure,
        Verdict::Undetermined => Outcome::Error,
    };
    (report.into(), outcome)
}

/// Shapes one product's report with its CLI presentation context (non-default `--root` hint suffix and BMF tool set).
fn answer_for(
    report: &CheckReport,
    bmf_tools: Option<&std::collections::BTreeSet<ToolId>>,
    root_flag: &str,
) -> (CheckReportSchema, Outcome) {
    let (mut schema, outcome) = answer(report);
    root_flag.clone_into(&mut schema.perf.root_flag);
    schema.perf_only = bmf_tools.is_some_and(|bmf| {
        !report.runs.is_empty()
            && report.runs.iter().all(|ran| bmf.contains(&ran.run.tool))
            && report.outcome.new.is_empty()
            && report.outcome.resolved.is_empty()
            && report.outcome.stale.is_empty()
            && schema.perf.spoke()
    });
    (schema, outcome)
}

impl From<&CheckReport> for CheckReportSchema {
    fn from(report: &CheckReport) -> Self {
        printed(report)
    }
}

/// The answer printed for one product's report: its violations, its tools' runs, the counts and the perf medians.
fn printed(report: &CheckReport) -> CheckReportSchema {
    let tools = report
        .runs
        .iter()
        .map(|run| ToolSchema {
            diagnostics: match run.run.status {
                Status::Failed(_) => Some((&run.failure_output).into()),
                Status::Completed => None,
            },
            id: run.run.tool.0.to_string(),
            reused: run.reuse == Reuse::Reused,
            error: match &run.run.status {
                Status::Completed => None,
                Status::Failed(cause) => Some(failure_schema(cause)),
            },
            test_failures: match &run.run.status {
                Status::Failed(Failure::TestsFailed { failures }) => {
                    failures.iter().map(TestFailureSchema::from).collect()
                }
                Status::Completed | Status::Failed(_) => Vec::new(),
            },
        })
        .collect();
    let judged = &report.outcome;
    let (reported, suppressed) = violations(judged);
    let shifted = shifted_from_judged(judged);
    CheckReportSchema {
        tools,
        violations: reported,
        suppressed,
        unjudged: unjudged(judged),
        since: match &report.against {
            Against::Lock | Against::Staged | Against::WorkingTree | Against::Files(_) => None,
            Against::Since(revision) => Some(revision.0.to_string()),
        },
        summary: SummarySchema {
            new: judged.new.len(),
            resolved: judged.resolved.len(),
            accepted: judged.accepted.len(),
            unjudged: judged.stale.len(),
        },
        perf: PerfSchema::from(&report.perf),
        failed_fixes: report
            .failed_fixes
            .iter()
            .map(|failed| FailedFixSchema {
                tool: failed.tool.0.to_string(),
                error: failure_schema(&failed.failure),
            })
            .collect(),
        sarif: None,
        perf_only: false,
        shifted,
    }
}

/// How a median stands against the lock.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub(super) enum PerfStatusSchema {
    /// Outside the best (beyond tolerance).
    Regressed,
    /// No record.
    Unseeded,
    /// Strictly better than the best.
    Improved,
    /// Its record is no longer reported.
    Resolved,
}

/// Whether lower or higher values are better for a measure, as JSON reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub(super) enum PerfDirectionSchema {
    /// Lower values are better.
    LowerIsBetter,
    /// Higher values are better.
    HigherIsBetter,
}

impl From<Direction> for PerfDirectionSchema {
    fn from(direction: Direction) -> Self {
        match direction {
            Direction::LowerIsBetter => Self::LowerIsBetter,
            Direction::HigherIsBetter => Self::HigherIsBetter,
        }
    }
}

/// One median that is not within its record, or a record that cannot be judged.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub(super) struct PerfFindingSchema {
    /// How it stands.
    status: PerfStatusSchema,
    /// The tool.
    tool: String,
    /// The benchmark.
    benchmark: String,
    /// The measure.
    measure: String,
    /// The median measured, when the tool reported one.
    value: Option<f64>,
    /// The best the lock records, when it records one.
    best: Option<f64>,
    /// Percentage change from `best` to `value`, when `best` is positive and the delta is finite.
    #[serde(skip_serializing_if = "Option::is_none")]
    delta_percent: Option<f64>,
    /// The measure's allowed tolerance in whole percent, for a regression.
    #[serde(skip_serializing_if = "Option::is_none")]
    tolerance_percent: Option<u32>,
    /// Whether lower or higher values are better for this measure, for judged regressions and improvements.
    #[serde(skip_serializing_if = "Option::is_none")]
    direction: Option<PerfDirectionSchema>,
}

/// The counts.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub(super) struct PerfSummarySchema {
    /// Medians over their best.
    pub regressed: usize,
    /// Medians with no record.
    pub unseeded: usize,
    /// Medians below their best: the lock's best was rewritten.
    pub improved: usize,
    /// Records no longer reported.
    pub resolved: usize,
    /// Medians within their record.
    pub held: u32,
}

/// What `check` prints of perf.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub(super) struct PerfSchema {
    /// The findings.
    pub findings: Vec<PerfFindingSchema>,
    /// The counts.
    pub summary: PerfSummarySchema,
    /// Whether the lock was rewritten for the improvements: it is not printed, only what the improved lines say.
    #[serde(skip)]
    pub rewriting: Rewriting,
    /// The `--root <path>` suffix for copy-pasteable hints, or empty for the default root.
    #[serde(skip)]
    pub root_flag: String,
}

/// Percentage change from `best` to `value`, omitted when `best` is non-positive or the result is non-finite.
fn delta_percent(best: f64, value: f64) -> Option<f64> {
    if best <= 0.0_f64 || !best.is_finite() {
        return None;
    }
    let delta = ((value - best) / best) * 100.0_f64;
    delta.is_finite().then_some(delta)
}

/// Formats a signed percentage delta (`+5.9%`, `-30.0%`), normalizing `-0.0%` to `+0.0%`.
fn format_delta(delta: f64) -> String {
    let formatted = format!("{delta:+.1}%");
    if formatted == "-0.0%" {
        "+0.0%".to_owned()
    } else {
        formatted
    }
}

/// Formats `<best> -> <value> (<delta>, tolerance T%, ceiling C|floor F)` for a regression, omitting `%` when `best` is zero.
fn regression_detail(each: &PerfFindingSchema) -> String {
    let best = each.best.unwrap_or_default();
    let value = each.value.unwrap_or_default();
    let tolerance = each.tolerance_percent.unwrap_or_default();
    let (direction, label) = match each.direction {
        Some(PerfDirectionSchema::HigherIsBetter) => (Direction::HigherIsBetter, "floor"),
        Some(PerfDirectionSchema::LowerIsBetter) | None => (Direction::LowerIsBetter, "ceiling"),
    };
    let limit = threshold(Number(best), Percent(tolerance), direction).0;
    match each.delta_percent {
        Some(delta) => format!(
            "{best} -> {value} ({}, tolerance {tolerance}%, {label} {limit})",
            format_delta(delta)
        ),
        None => format!("{best} -> {value} (tolerance {tolerance}%, {label} {limit})"),
    }
}

/// Formats `<best> -> <value> (<delta>), <action>` for an improvement, omitting `%` when `best` is zero.
fn improvement_detail(each: &PerfFindingSchema, rewriting: Rewriting, root_flag: &str) -> String {
    let best = each.best.unwrap_or_default();
    let value = each.value.unwrap_or_default();
    let action = match rewriting {
        Rewriting::Written => "commit the lock".to_owned(),
        Rewriting::Withheld => format!(
            "the lock is left as it is: a plain `asymptote check{root_flag}` rewrites the best"
        ),
    };
    match each.delta_percent {
        Some(delta) => format!("{best} -> {value} ({}), {action}", format_delta(delta)),
        None => format!("{best} -> {value}, {action}"),
    }
}

/// A perf finding of `status` for one measure, with no value or best to show.
fn finding(
    status: PerfStatusSchema,
    tool: &ToolId,
    benchmark: &BenchmarkName,
    measure: &MeasureName,
) -> PerfFindingSchema {
    PerfFindingSchema {
        status,
        tool: tool.0.to_string(),
        benchmark: benchmark.0.to_string(),
        measure: measure.0.to_string(),
        value: None,
        best: None,
        delta_percent: None,
        tolerance_percent: None,
        direction: None,
    }
}

/// The finding of a record's own measure.
fn recorded(status: PerfStatusSchema, key: &PerfKey) -> PerfFindingSchema {
    finding(status, &key.tool, &key.benchmark, &key.measure)
}

impl From<&PerfOutcome> for PerfSchema {
    fn from(outcome: &PerfOutcome) -> Self {
        let mut findings = Vec::new();
        findings.extend(outcome.regressed.iter().map(|each| {
            let key = &each.record.key;
            PerfFindingSchema {
                value: Some(each.value.0),
                best: Some(each.record.best.0),
                delta_percent: delta_percent(each.record.best.0, each.value.0),
                tolerance_percent: Some(each.tolerance.0),
                direction: Some(PerfDirectionSchema::from(each.direction)),
                ..finding(
                    PerfStatusSchema::Regressed,
                    &key.tool,
                    &key.benchmark,
                    &key.measure,
                )
            }
        }));
        findings.extend(outcome.unseeded.iter().map(|each| PerfFindingSchema {
            value: Some(each.value.0),
            ..finding(
                PerfStatusSchema::Unseeded,
                &each.key.tool,
                &each.key.benchmark,
                &each.key.measure,
            )
        }));
        findings.extend(outcome.improved.iter().map(|each| {
            let key = &each.record.key;
            PerfFindingSchema {
                value: Some(each.value.0),
                best: Some(each.record.best.0),
                delta_percent: delta_percent(each.record.best.0, each.value.0),
                direction: Some(PerfDirectionSchema::from(each.direction)),
                ..finding(
                    PerfStatusSchema::Improved,
                    &key.tool,
                    &key.benchmark,
                    &key.measure,
                )
            }
        }));
        findings.extend(outcome.resolved.iter().map(|each| PerfFindingSchema {
            best: Some(each.best.0),
            ..recorded(PerfStatusSchema::Resolved, &each.key)
        }));
        Self {
            findings,
            summary: PerfSummarySchema {
                regressed: outcome.regressed.len(),
                unseeded: outcome.unseeded.len(),
                improved: outcome.improved.len(),
                resolved: outcome.resolved.len(),
                held: outcome.held.0,
            },
            rewriting: outcome.rewriting,
            root_flag: String::new(),
        }
    }
}

impl PerfSchema {
    /// Whether the run measured anything worth a word in the summary.
    pub(super) fn spoke(&self) -> bool {
        self.summary.held > 0 || !self.findings.is_empty()
    }

    /// Whether perf has nothing to say.
    pub(super) fn silent(&self) -> bool {
        !self.spoke()
    }

    /// Writes one line for each finding.
    pub(super) fn lines(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for each in &self.findings {
            let name = format!("{}/{}", each.benchmark, each.measure);
            match each.status {
                PerfStatusSchema::Regressed => writeln!(
                    formatter,
                    "regressed: {name} {} ({})",
                    regression_detail(each),
                    each.tool
                )?,
                PerfStatusSchema::Unseeded => writeln!(
                    formatter,
                    "unseeded: {name} {}; seed with `asymptote up{} --reason <why> --tool {}`",
                    each.value.unwrap_or_default(),
                    self.root_flag,
                    each.tool
                )?,
                PerfStatusSchema::Improved => writeln!(
                    formatter,
                    "improved: {name} {} ({})",
                    improvement_detail(each, self.rewriting, &self.root_flag),
                    each.tool
                )?,
                PerfStatusSchema::Resolved => writeln!(
                    formatter,
                    "resolved: {name} is no longer reported by {}; `asymptote down{}` drops its record",
                    each.tool, self.root_flag
                )?,
            }
        }
        Ok(())
    }

    /// Writes the standalone perf counts without a leading findings summary.
    pub(super) fn standalone_counts(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        let summary = &self.summary;
        write!(
            formatter,
            "perf: {} regressed, {} unseeded, {} improved, {} resolved, {} held",
            summary.regressed, summary.unseeded, summary.improved, summary.resolved, summary.held
        )
    }

    /// Writes the counts, after the summary of the findings.
    pub(super) fn counts(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("; ")?;
        self.standalone_counts(formatter)
    }
}

/// What one product answered.
pub(super) struct CheckedSchema {
    /// Its path from the workspace root: `.` for the root itself.
    pub path: String,
    /// The report, or why it could not be made.
    pub answer: Result<CheckReport, CheckError>,
}

/// The one product's report a SARIF log is rendered from, when `--format sarif` asked for one on a run check.
pub(super) fn sarif_report(
    format: Format,
    mode: CheckMode,
    checked: &[(String, Result<CheckReport, CheckError>)],
) -> Option<&CheckReport> {
    if format != Format::Sarif || mode == CheckMode::Plan {
        return None;
    }
    checked.first()?.1.as_ref().ok() // tastemaker-ignore[idiomatic.arch/no-ok-on-result]: a product whose check failed has no SARIF log to render: its error is said in the answer (`answered`)
}

/// One configured tool's planned action under `check --plan`, as JSON reads it.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub(super) struct PlannedToolSchema {
    /// The tool id in manifest order.
    pub id: String,
    /// `"run"` or `"skip"`.
    pub action: String,
    /// Human-readable reason for the action.
    pub reason: String,
    /// Matched file path, when selected by a target glob match.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub matched_path: Option<String>,
}

/// Counts of tools to run and skipped in one product's `check --plan`.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub(super) struct PlanSummarySchema {
    /// Configured tools selected to run.
    pub to_run: usize,
    /// Configured tools skipped.
    pub skipped: usize,
}

/// What `check --plan` prints for one product.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub(super) struct CheckPlanSchema {
    /// Each configured tool in manifest order with its planned action and reason.
    pub tools: Vec<PlannedToolSchema>,
    /// Counts of tools to run and skipped.
    pub summary: PlanSummarySchema,
}

impl From<&[PlannedTool]> for CheckPlanSchema {
    fn from(entries: &[PlannedTool]) -> Self {
        let tools: Vec<PlannedToolSchema> = entries
            .iter()
            .map(|entry| {
                let (action, reason, matched_path) = match &entry.decision {
                    PlanDecision::Run(RunReason::Untargeted) => {
                        ("run", "untargeted".to_owned(), None)
                    }
                    PlanDecision::Run(RunReason::FullCheck) => {
                        ("run", "full check".to_owned(), None)
                    }
                    PlanDecision::Run(RunReason::MatchedPath(path)) => (
                        "run",
                        format!("matched {}", path.0),
                        Some(path.0.to_string()),
                    ),
                    PlanDecision::Run(RunReason::LockChanged) => {
                        ("run", "lock changed".to_owned(), None)
                    }
                    PlanDecision::Skip(SkipReason::OutsideGroups) => {
                        ("skip", "outside --groups".to_owned(), None)
                    }
                    PlanDecision::Skip(SkipReason::OutsideTools) => {
                        ("skip", "outside --tool".to_owned(), None)
                    }
                    PlanDecision::Skip(SkipReason::OutsideGroupsAndTools) => {
                        ("skip", "outside --groups / --tool".to_owned(), None)
                    }
                    PlanDecision::Skip(SkipReason::NoMatchedFiles) => {
                        ("skip", "no files matched targets".to_owned(), None)
                    }
                    PlanDecision::Skip(SkipReason::Untargeted) => {
                        ("skip", "untargeted".to_owned(), None)
                    }
                };
                PlannedToolSchema {
                    id: entry.tool.0.to_string(),
                    action: action.to_owned(),
                    reason,
                    matched_path,
                }
            })
            .collect();
        let to_run = tools.iter().filter(|tool| tool.action == "run").count();
        let skipped = tools.len().saturating_sub(to_run);
        Self {
            tools,
            summary: PlanSummarySchema { to_run, skipped },
        }
    }
}

impl std::fmt::Display for CheckPlanSchema {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for tool in &self.tools {
            let label = if tool.action == "run" { "RUN " } else { "SKIP" };
            writeln!(f, "{label} {} ({})", tool.id, tool.reason)?;
        }
        writeln!(
            f,
            "{} to run, {} skipped",
            self.summary.to_run, self.summary.skipped
        )
    }
}

/// What `check` prints: the standard product/workspace answer, GitHub Actions workflow commands, or a `--plan`.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum CheckAnswerSchema {
    /// Findings, perf, and tool runs of a check.
    Report {
        /// The structured product or workspace answer (for terminal, markdown, JSON, and SARIF).
        answer: AnswerSchema<CheckReportSchema>,
        /// GitHub Actions workflow commands, populated only under `--format github`.
        github: Option<String>,
    },
    /// Planned tool selection of `check --plan` (terminal, markdown, JSON, and plain text fallback for github/sarif).
    Plan(AnswerSchema<CheckPlanSchema>),
}

impl std::fmt::Display for CheckAnswerSchema {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Report { answer, github } => {
                if let Some(commands) = github {
                    return f.write_str(commands);
                }
                answer.fmt(f)
            }
            Self::Plan(answer) => answer.fmt(f),
        }
    }
}

impl crate::output::Encoded for CheckAnswerSchema {
    fn json(
        &self,
        to: &mut dyn std::io::Write,
        spacing: crate::output::Spacing,
    ) -> std::io::Result<()> {
        match self {
            Self::Report { answer, .. } => answer.json(to, spacing),
            Self::Plan(answer) => answer.json(to, spacing),
        }
    }
}

/// The answer for `check --plan` across one product or a workspace; exits 0 when every product planned cleanly, or
/// ends as an error when any product failed to plan.
fn answered_plan(
    layout: Layout,
    root_flag: &str,
    products: Vec<(String, Result<CheckReport, CheckError>)>,
) -> Result<(CheckAnswerSchema, Outcome), Outcome> {
    if layout == Layout::Product {
        return match products.into_iter().next() {
            Some((_, Ok(report))) => Ok((
                CheckAnswerSchema::Plan(AnswerSchema::Product(Box::new(CheckPlanSchema::from(
                    report.planned.as_slice(),
                )))),
                Outcome::Success,
            )),
            Some((_, Err(error))) => Err(crate::output::schemas::fail_at(
                &error,
                root_flag,
                Outcome::Error,
            )),
            None => Ok((
                CheckAnswerSchema::Plan(AnswerSchema::Workspace(WorkspaceSchema {
                    members: Vec::new(),
                })),
                Outcome::Success,
            )),
        };
    }
    let mut outcome = Outcome::Success;
    let mut members = Vec::new();
    for (path, planned) in products {
        match planned {
            Ok(report) => members.push(MemberSchema {
                path,
                report: CheckPlanSchema::from(report.planned.as_slice()),
            }),
            Err(error) => {
                outcome = worst(
                    outcome,
                    crate::output::schemas::fail_at(&error, root_flag, Outcome::Error),
                );
            }
        }
    }
    Ok((
        CheckAnswerSchema::Plan(AnswerSchema::Workspace(WorkspaceSchema { members })),
        outcome,
    ))
}

/// Escapes a GitHub Actions workflow-command property value (`file`, `title`).
fn escape_github_property(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '%' => escaped.push_str("%25"),
            '\r' => escaped.push_str("%0D"),
            '\n' => escaped.push_str("%0A"),
            ':' => escaped.push_str("%3A"),
            ',' => escaped.push_str("%2C"),
            other => escaped.push(other),
        }
    }
    escaped
}

/// Escapes a GitHub Actions workflow-command message body.
fn escape_github_data(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '%' => escaped.push_str("%25"),
            '\r' => escaped.push_str("%0D"),
            '\n' => escaped.push_str("%0A"),
            other => escaped.push(other),
        }
    }
    escaped
}

/// Strips leading `./` segments while preserving an initially absolute `/` path.
fn strip_leading_dot_slash(mut path: &str) -> &str {
    while let Some(rest) = path.strip_prefix("./") {
        path = rest.trim_start_matches('/');
    }
    path
}

/// Joins a workspace member's path with a product-relative file path so paths resolve from the workspace root.
fn workspace_file_path(member_path: &str, file: &str) -> String {
    let normalized_member = member_path.replace('\\', "/");
    let base = strip_leading_dot_slash(&normalized_member).trim_end_matches('/');
    let normalized_file = file.replace('\\', "/");
    let rel = strip_leading_dot_slash(&normalized_file);
    if rel.is_empty() || rel == "." {
        return String::new();
    }
    let is_drive_abs = rel.as_bytes().get(1) == Some(&b':')
        && rel.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
        && rel.as_bytes().get(2) == Some(&b'/');
    if base.is_empty() || base == "." || rel.starts_with('/') || is_drive_abs {
        rel.to_owned()
    } else {
        format!("{base}/{rel}")
    }
}

/// Formats one GitHub Actions workflow command (`::<level> <props>::<message>`).
fn github_command(
    level: &str,
    file: Option<&str>,
    line: Option<u32>,
    col: Option<u32>,
    title: &str,
    message: &str,
) -> String {
    let mut props = Vec::new();
    if let Some(path) = file.filter(|path| !path.is_empty()) {
        props.push(format!("file={}", escape_github_property(path)));
        if let Some(number) = line {
            props.push(format!("line={number}"));
            if let Some(column) = col {
                props.push(format!("col={column}"));
            }
        }
    }
    props.push(format!("title={}", escape_github_property(title)));
    format!(
        "::{level} {}::{}",
        props.join(","),
        escape_github_data(message)
    )
}

/// Appends GitHub Actions workflow commands for a tool's failing `JUnit` test cases.
fn push_github_junit_failures(
    lines: &mut Vec<String>,
    member_path: &str,
    tool: &str,
    failures: &[TestFailure],
) {
    if failures.is_empty() {
        lines.push(github_command(
            "error",
            None,
            None,
            None,
            &format!("{tool} failed"),
            "tests failed",
        ));
        return;
    }
    for item in failures {
        let ident = test_identifier(item);
        let title = format!("{tool}: {ident}");
        let summary = if item.message.0.is_empty() {
            match item.outcome {
                TestOutcome::Failure => "test failed",
                TestOutcome::Error => "test errored",
            }
        } else {
            &item.message.0
        };
        let body = if !item.detail.0.is_empty() && item.detail.0.trim() != item.message.0.trim() {
            format!("{summary}\n{}", item.detail.0)
        } else {
            summary.to_owned()
        };
        let (file, line) = match &item.location {
            TestLocation::Line(path, number) => (
                Some(workspace_file_path(member_path, &path.0)),
                Some(number.0),
            ),
            TestLocation::File(path) => (Some(workspace_file_path(member_path, &path.0)), None),
            TestLocation::Unknown => (None, None),
        };
        lines.push(github_command(
            "error",
            file.as_deref(),
            line,
            None,
            &title,
            &body,
        ));
    }
}

/// Appends GitHub Actions workflow commands for one failed tool run.
fn push_github_tool_failure(
    lines: &mut Vec<String>,
    member_path: &str,
    tool: &str,
    cause: &Failure,
) {
    match cause {
        Failure::TestsFailed { failures } => {
            push_github_junit_failures(lines, member_path, tool, failures);
        }
        Failure::Exited { code, stderr } => {
            let title = format!("{tool} failed (exit {})", code.0);
            let body = if stderr.0.trim().is_empty() {
                format!("exited {}", code.0)
            } else {
                stderr.0.to_string()
            };
            lines.push(github_command("error", None, None, None, &title, &body));
        }
        Failure::Signalled { stderr } => {
            let title = format!("{tool} failed (signal)");
            let body = if stderr.0.trim().is_empty() {
                "ended by signal".to_owned()
            } else {
                stderr.0.to_string()
            };
            lines.push(github_command("error", None, None, None, &title, &body));
        }
        Failure::TimedOut { after } => {
            let title = format!("{tool} failed (timed out)");
            let body = format!("ran past its timeout of {} s", after.0);
            lines.push(github_command("error", None, None, None, &title, &body));
        }
        Failure::Unstartable(problem) => {
            let title = format!("{tool} failed (unstartable)");
            let body = format!("could not start: {}", problem.0);
            lines.push(github_command("error", None, None, None, &title, &body));
        }
        Failure::Unreadable { problem, stderr } => {
            let title = format!("{tool} failed (unreadable)");
            let body = if stderr.0.trim().is_empty() {
                problem.0.to_string()
            } else {
                format!("{}\n{}", problem.0, stderr.0)
            };
            lines.push(github_command("error", None, None, None, &title, &body));
        }
    }
}

/// Appends GitHub Actions workflow commands for one product's report across SARIF, BMF perf, `JUnit`, and tool exits.
fn push_github_product(
    lines: &mut Vec<String>,
    member_path: &str,
    report: &CheckReport,
    schema: &CheckReportSchema,
    root_flag: &str,
) {
    let ignored = schema
        .suppressed
        .iter()
        .map(|each| (&each.finding, Standing::Suppressed));
    let shown = schema
        .violations
        .iter()
        .map(|found| (found, Standing::Reported))
        .chain(ignored);
    for (found, item_standing) in shown.filter(|(found, _)| found.status != ACCEPTED) {
        let full_path = workspace_file_path(member_path, &found.path);
        let title = format!("{}/{}", found.tool, found.rule);
        let shifted = is_shifted_row(found, item_standing, &schema.shifted);
        let message = match (found.status.as_str(), item_standing, shifted) {
            (RESOLVED, Standing::Suppressed, true) => format!(
                "{} (resolved; in-source ignore line fingerprint likely shifted; run `asymptote down{root_flag}` to re-key)",
                found.message
            ),
            (RESOLVED, Standing::Reported, true) => format!(
                "{} (resolved; baselined line fingerprint likely shifted; fix it, keep the baselined line unchanged, or re-baseline with `asymptote up{root_flag} --reason <why>` and `asymptote down{root_flag}`)",
                found.message
            ),
            (RESOLVED, _, false) => format!(
                "{} (resolved; run `asymptote down{root_flag}`)",
                found.message
            ),
            (_, Standing::Suppressed, true) => format!(
                "{} (an in-source ignore; line fingerprint likely shifted; run `asymptote down{root_flag}` to re-key)",
                found.message
            ),
            (_, Standing::Suppressed, false) => format!("{} (an in-source ignore)", found.message),
            (_, Standing::Reported, true) => format!(
                "{} (baselined line fingerprint likely shifted; fix it, keep the baselined line unchanged, or re-baseline with `asymptote up{root_flag} --reason <why>` and `asymptote down{root_flag}`)",
                found.message
            ),
            (_, Standing::Reported, false) => found.message.clone(),
        };
        lines.push(github_command(
            "error",
            Some(&full_path),
            found.line,
            found.column,
            &title,
            &message,
        ));
    }

    for each in &schema.perf.findings {
        let name = format!("{}/{}", each.benchmark, each.measure);
        let (level, title, message) = match each.status {
            PerfStatusSchema::Regressed => (
                "error",
                format!("{} regression: {name}", each.tool),
                regression_detail(each),
            ),
            PerfStatusSchema::Unseeded => (
                "error",
                format!("{} unseeded: {name}", each.tool),
                format!(
                    "{}; seed with `asymptote up{root_flag} --reason <why> --tool {}`",
                    each.value.unwrap_or_default(),
                    each.tool
                ),
            ),
            PerfStatusSchema::Improved => (
                "notice",
                format!("{} improvement: {name}", each.tool),
                improvement_detail(each, schema.perf.rewriting, root_flag),
            ),
            PerfStatusSchema::Resolved => (
                "error",
                format!("{} resolved: {name}", each.tool),
                format!(
                    "no longer reported by {}; `asymptote down{root_flag}` drops its record",
                    each.tool
                ),
            ),
        };
        lines.push(github_command(level, None, None, None, &title, &message));
    }

    for ran in &report.runs {
        if let Status::Failed(cause) = &ran.run.status {
            push_github_tool_failure(lines, member_path, &ran.run.tool.0, cause);
        }
    }
}

/// Joins rendered GitHub Actions workflow-command lines with a trailing newline when non-empty.
fn finish_github_lines(lines: &[String]) -> String {
    if lines.is_empty() {
        String::new()
    } else {
        let mut rendered = lines.join("\n");
        rendered.push('\n');
        rendered
    }
}

/// The answer for what each product answered, and the outcome it ends the command as: for a workspace the worst
/// among the products, an error when one could not answer or a tool failed, a failure when something is new or
/// resolved. A product that could not answer says why on stderr, as does each fix that failed.
///
/// # Errors
///
/// The outcome the command ends as, when one product alone was checked and could not answer.
pub(super) fn answered(
    layout: Layout,
    edge: &crate::edge::Edge,
    mode: CheckMode,
    products: Vec<(String, Result<CheckReport, CheckError>)>,
    sarif: Option<String>,
    bmf_tools: &std::collections::BTreeMap<String, std::collections::BTreeSet<ToolId>>,
) -> Result<(CheckAnswerSchema, Outcome), Outcome> {
    let root_flag = crate::output::schemas::root_flag(edge);
    if mode == CheckMode::Plan {
        return answered_plan(layout, &root_flag, products);
    }
    let checked: Vec<CheckedSchema> = products
        .into_iter()
        .map(|(path, answer)| CheckedSchema { path, answer })
        .collect();
    for line in said(layout, &checked) {
        crate::output::said(&line);
    }
    let want_github = edge.format == Format::Github;
    let mut github_lines = Vec::new();
    if layout == Layout::Product {
        return match checked.first().map(|each| (&each.path, &each.answer)) {
            Some((path, Ok(report))) => {
                let (schema, outcome) = answer_for(report, bmf_tools.get(path), &root_flag);
                if want_github {
                    push_github_product(&mut github_lines, path, report, &schema, &root_flag);
                }
                Ok((
                    CheckAnswerSchema::Report {
                        answer: AnswerSchema::Product(Box::new(CheckReportSchema {
                            sarif,
                            ..schema
                        })),
                        github: want_github.then(|| finish_github_lines(&github_lines)),
                    },
                    outcome,
                ))
            }
            Some((_, Err(error))) => Err(crate::output::schemas::fail_at(
                error,
                &root_flag,
                Outcome::Error,
            )),
            None => Ok((
                CheckAnswerSchema::Report {
                    answer: AnswerSchema::Workspace(WorkspaceSchema {
                        members: Vec::new(),
                    }),
                    github: want_github.then(String::new),
                },
                Outcome::Success,
            )),
        };
    }
    let mut outcome = Outcome::Success;
    let mut members = Vec::new();
    for each in &checked {
        match &each.answer {
            Ok(report) => {
                let (schema, ended) = answer_for(report, bmf_tools.get(&each.path), &root_flag);
                outcome = worst(outcome, ended);
                if want_github {
                    push_github_product(&mut github_lines, &each.path, report, &schema, &root_flag);
                }
                members.push(MemberSchema {
                    path: each.path.clone(),
                    report: schema,
                });
            }
            Err(error) => {
                outcome = worst(
                    outcome,
                    crate::output::schemas::fail_at(error, &root_flag, Outcome::Error),
                );
                if want_github {
                    github_lines.push(github_command(
                        "error",
                        None,
                        None,
                        None,
                        &format!("{} failed", each.path),
                        &error.to_string(),
                    ));
                }
            }
        }
    }
    Ok((
        CheckAnswerSchema::Report {
            answer: AnswerSchema::Workspace(WorkspaceSchema { members }),
            github: want_github.then(|| finish_github_lines(&github_lines)),
        },
        outcome,
    ))
}

/// The lines said on stderr in every format, `--quiet` included, beside the answer that carries them too: each fix
/// that failed and each tool that failed, an error the exit code alone would leave unexplained. A workspace prefixes
/// each with its product's path.
pub(super) fn said(layout: Layout, checked: &[CheckedSchema]) -> Vec<String> {
    let mut lines = Vec::new();
    for each in checked {
        let Ok(report) = &each.answer else {
            continue;
        };
        let fixes = report
            .failed_fixes
            .iter()
            .map(|failed| format!("{}: {}", failed.tool.0, fix_failure(&failed.failure)));
        let tools = report.runs.iter().flat_map(|ran| match &ran.run.status {
            Status::Failed(Failure::TestsFailed { failures }) => {
                test_failure_lines(&ran.run.tool.0, failures)
            }
            Status::Failed(cause) => {
                vec![format!("{}: failed: {}", ran.run.tool.0, failure(cause))]
            }
            Status::Completed => Vec::new(),
        });
        lines.extend(fixes.chain(tools).map(|line| match layout {
            Layout::Product => line,
            Layout::Workspace => prefixed(&each.path, &line),
        }));
    }
    lines
}

/// The worse of two outcomes: an error, then a failure, then a success.
fn worst(left: Outcome, right: Outcome) -> Outcome {
    if left.code() >= right.code() {
        left
    } else {
        right
    }
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
