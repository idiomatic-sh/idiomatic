// tastemaker-ignore[idiomatic.arch/file-length]: the adapter spec places one schemas.rs for an adapter's wire forms: the store's tables are one postcard format, each table's writing beside its reading and every row naming the one strings table, so a column changes in both directions at once, and no other role could take half of it.
//! The tables of `check`'s store, written with postcard: flat rows whose shared texts live once in `strings` and are
//! named by index, while failure details, captured streams, and `JUnit` test failures live inline on their rows.
//! `tools` holds each tool's run, `test_failures` the failing test cases of `JUnit` runs bound by scan index, `rules`
//! the rules a run said it evaluated, `inputs` what each pathspec of a tool's inputs came to, `violations` what it
//! reported, `measurements` what a perf tool measured, and `files` the stamp of each file the judgement rests on. The
//! build is kept once. A store that does not decode, has trailing bytes, or whose rows name a text or scan it does not
//! hold, is a cold miss.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::constants::DETACHED;
use super::errors::CheckStorePostcardError;
use crate::outbound::check_store::types::{Build, KeptReport, Stored};
use asymptote_values::domain::judgement::types::{
    Code, Failure, Inventory, Problem, Run, Status, Tail, TestClass, TestFailure, TestLocation,
    TestName, TestOutcome,
};
use asymptote_values::domain::manifest::types::{Pathspec, Seconds};
use asymptote_values::domain::operations::types::{BenchmarkName, MeasureName, Number, Revision};
use asymptote_values::domain::perf::types::{Measurement, Spread};
use asymptote_values::domain::renames::types::Head;
use asymptote_values::domain::reports::types::{
    DiagnosticText, Digest, FailureOutput, FileRecord, Keeping, Moment, NamedInput, Recorded,
    Report, Scanned, Size, Stamped,
};
use asymptote_values::domain::violations::service::{level_of, word};
use asymptote_values::domain::violations::types::{
    ColumnNumber, Fingerprint, Fingerprinted, Justification, LevelWord, LineNumber, MessageText,
    Place, RepoPath, RuleId, Suppression, ToolId, Violation,
};

/// One failing or erroring test case, bound to its owning scan index in `tools`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct TestFailureRowSchema {
    /// Position of the owning failed scan in `tools`.
    scan: usize,
    /// Classname attribute, empty when absent.
    classname: String,
    /// Test case name.
    name: String,
    /// Optional source file.
    file: Option<String>,
    /// Optional one-based line number.
    line: Option<u32>,
    /// True when the test case was an `<error>`, false for `<failure>`.
    is_error: bool,
    /// Failure message, empty when absent.
    message: String,
    /// Bounded failure body tail, empty when absent.
    detail: String,
}

impl From<(usize, &TestFailure)> for TestFailureRowSchema {
    fn from((scan, failure): (usize, &TestFailure)) -> Self {
        let (file, line) = match &failure.location {
            TestLocation::Unknown => (None, None),
            TestLocation::File(path) => (Some(path.0.to_string()), None),
            TestLocation::Line(path, number) => (Some(path.0.to_string()), Some(number.0)),
        };
        Self {
            scan,
            classname: failure.classname.0.to_string(),
            name: failure.name.0.to_string(),
            file,
            line,
            is_error: matches!(failure.outcome, TestOutcome::Error),
            message: failure.message.0.to_string(),
            detail: failure.detail.0.to_string(),
        }
    }
}

impl From<TestFailureRowSchema> for TestFailure {
    fn from(schema: TestFailureRowSchema) -> Self {
        let location = match (schema.file, schema.line) {
            (Some(file), Some(line)) => TestLocation::Line(RepoPath(file.into()), LineNumber(line)),
            (Some(file), None) => TestLocation::File(RepoPath(file.into())),
            (None, _) => TestLocation::Unknown,
        };
        Self {
            classname: TestClass(schema.classname.into()),
            name: TestName(schema.name.into()),
            location,
            outcome: if schema.is_error {
                TestOutcome::Error
            } else {
                TestOutcome::Failure
            },
            message: MessageText(schema.message.into()),
            detail: Tail(schema.detail.into()),
        }
    }
}

/// Exact failure details of a tool run.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
enum FailureSchema {
    /// A non-verdict exit, with its concise display tail.
    Exited {
        /// Native process exit status.
        code: i32,
        /// The bounded display tail, separately from full output.
        stderr: String,
    },
    /// A signal ended the process.
    Signalled {
        /// The bounded display tail.
        stderr: String,
    },
    /// The configured deadline expired.
    TimedOut {
        /// Deadline in seconds.
        after: u64,
    },
    /// Starting the process failed.
    Unstartable {
        /// Exact launch error.
        problem: String,
    },
    /// A successful process output could not be decoded.
    Unreadable {
        /// Exact decoder error.
        problem: String,
        /// Bounded display tail.
        stderr: String,
    },
    /// A `JUnit` report contained failing or erroring test cases (carried in `StoreSchema::test_failures`).
    TestsFailed,
}

impl From<&Failure> for FailureSchema {
    fn from(failure: &Failure) -> Self {
        match failure {
            Failure::Exited { code, stderr } => Self::Exited {
                code: code.0,
                stderr: stderr.0.to_string(),
            },
            Failure::Signalled { stderr } => Self::Signalled {
                stderr: stderr.0.to_string(),
            },
            Failure::TimedOut { after } => Self::TimedOut { after: after.0 },
            Failure::Unstartable(problem) => Self::Unstartable {
                problem: problem.0.to_string(),
            },
            Failure::Unreadable { problem, stderr } => Self::Unreadable {
                problem: problem.0.to_string(),
                stderr: stderr.0.to_string(),
            },
            Failure::TestsFailed { .. } => Self::TestsFailed,
        }
    }
}

/// Captured process streams of a failed scan, distinct from no capture.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
enum OutputSchema {
    /// No process streams were captured.
    Unavailable,
    /// Both complete observed streams, including genuinely empty ones.
    Captured {
        /// Complete standard output.
        stdout: String,
        /// Complete standard error.
        stderr: String,
        /// Execution fingerprint, absent only when inputs could not be stamped.
        inputs_digest: Option<String>,
    },
}

impl From<&FailureOutput> for OutputSchema {
    fn from(output: &FailureOutput) -> Self {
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

impl From<OutputSchema> for FailureOutput {
    fn from(output: OutputSchema) -> Self {
        match output {
            OutputSchema::Unavailable => Self::Unavailable,
            OutputSchema::Captured {
                stdout,
                stderr,
                inputs_digest,
            } => Self::Captured {
                stdout: DiagnosticText(stdout.into()),
                stderr: DiagnosticText(stderr.into()),
                inputs: inputs_digest.map_or(Stamped::Unstamped, |digest| {
                    Stamped::Digested(Digest(digest.into()))
                }),
            },
        }
    }
}

/// Whether a kept run belongs to the check that kept the store or an earlier one.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
enum KeepingSchema {
    /// Ran in the check that kept the store.
    Current,
    /// Completed in an earlier check and retained for reuse.
    Retained,
}

impl From<Keeping> for KeepingSchema {
    fn from(keeping: Keeping) -> Self {
        match keeping {
            Keeping::Current => Self::Current,
            Keeping::Retained => Self::Retained,
        }
    }
}

impl From<KeepingSchema> for Keeping {
    fn from(keeping: KeepingSchema) -> Self {
        match keeping {
            KeepingSchema::Current => Self::Current,
            KeepingSchema::Retained => Self::Retained,
        }
    }
}

/// One tool's run.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct ToolRowSchema {
    /// The tool's id, as `asymptote.toml` writes it.
    tool_id: u32,
    /// The stamp of its inputs; none when they could not be listed.
    inputs_digest: Option<u32>,
    /// Whether this check ran the tool or retained an earlier completed run.
    keeping: KeepingSchema,
    /// Exact failure details; none when the run completed.
    failure: Option<FailureSchema>,
    /// Captured process streams on failed runs; `Unavailable` on completed runs or uncaptured failures.
    output: OutputSchema,
}

/// A rule a tool's run said it evaluated.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct RuleRowSchema {
    /// The tool.
    tool_id: u32,
    /// The rule.
    rule: u32,
}

/// What one pathspec of a tool's inputs came to.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct InputRowSchema {
    /// The tool.
    tool_id: u32,
    /// The pathspec, as `inputs` writes it.
    path: u32,
    /// The digest of the node it names in the input tree.
    digest: u32,
}

/// One violation a tool reported.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct ViolationRowSchema {
    /// The tool.
    tool_id: u32,
    /// The rule.
    rule: u32,
    /// Its fingerprint; none when its line could not be read.
    fingerprint: Option<u64>,
    /// The tool's message.
    description: u32,
    /// The file.
    path: u32,
    /// Its line, when it has one.
    line: Option<u32>,
    /// Its column, when it has one.
    column: Option<u32>,
    /// `note`, `warning` or `error`.
    level: u32,
    /// Whether an in-source ignore accepts it.
    accepted: bool,
    /// Why, as the ignore says it, when one accepts it.
    reasons: Option<u32>,
}

/// What a perf tool measured.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct MeasurementRowSchema {
    /// The tool.
    tool_id: u32,
    /// The benchmark.
    benchmark: u32,
    /// The measure.
    measure: u32,
    /// The median.
    value: f64,
    /// The spread's low end, when the tool gave one.
    lower: Option<f64>,
    /// The spread's high end, when the tool gave one.
    upper: Option<f64>,
}

/// One file the judgement rests on: the stamp of its bytes and what its size and modification time were then.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct FileRowSchema {
    /// The file.
    path: u32,
    /// The digest of its bytes.
    digest: u32,
    /// Its size.
    size: u64,
    /// Its modification time, in nanoseconds since the Unix epoch.
    modified: u64,
}

/// The store: the build and what is kept once, then each flat table.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(super) struct StoreSchema {
    /// The build that wrote it: another build's store opens empty.
    build: String,
    /// The commit the check ran on, or `DETACHED`; none when no check kept a report.
    head: Option<u32>,
    /// When the file records were taken, in nanoseconds since the Unix epoch.
    taken: u64,
    /// Every text the rows name, each once, by its position.
    strings: Vec<String>,
    /// The tools' runs.
    tools: Vec<ToolRowSchema>,
    /// Failing or erroring test cases of `TestsFailed` runs, each bound to its index in `tools`.
    test_failures: Vec<TestFailureRowSchema>,
    /// The rules they said they evaluated.
    rules: Vec<RuleRowSchema>,
    /// What each tool's pathspecs came to.
    inputs: Vec<InputRowSchema>,
    /// What the tools reported.
    violations: Vec<ViolationRowSchema>,
    /// What the perf tools measured.
    measurements: Vec<MeasurementRowSchema>,
    /// The files the judgement rests on.
    files: Vec<FileRowSchema>,
}

/// The texts a store being written names, each numbered once.
#[derive(Default)]
struct StringsSchema {
    /// The number of each text.
    ids: HashMap<String, u32>,
    /// The texts, by number.
    texts: Vec<String>,
}

/// The number of `text` in `strings`, numbering it when it is new.
fn id(strings: &mut StringsSchema, text: &str) -> u32 {
    if let Some(known) = strings.ids.get(text) {
        return *known;
    }
    let next = u32::try_from(strings.texts.len()).unwrap_or(u32::MAX);
    strings.texts.push(text.to_owned());
    let _: Option<u32> = strings.ids.insert(text.to_owned(), next);
    next
}

/// Nanoseconds as the store keeps them, past `u64` saturated.
fn nanoseconds(moment: Moment) -> u64 {
    u64::try_from(moment.0).unwrap_or(u64::MAX)
}

/// Adds the rows of one scan to `store`.
fn add_scan(
    store: &mut StoreSchema,
    strings: &mut StringsSchema,
    scan_index: usize,
    scan: &Scanned,
) {
    let tool_id = id(strings, &scan.run.tool.0);
    let (failure, output) = match &scan.run.status {
        Status::Completed => (None, OutputSchema::Unavailable),
        Status::Failed(failure) => {
            if let Failure::TestsFailed { failures } = failure {
                for item in failures {
                    store
                        .test_failures
                        .push(TestFailureRowSchema::from((scan_index, item)));
                }
            }
            (Some(failure.into()), (&scan.failure_output).into())
        }
    };
    store.tools.push(ToolRowSchema {
        tool_id,
        inputs_digest: match &scan.stamp {
            Stamped::Digested(stamp) => Some(id(strings, &stamp.0)),
            Stamped::Unstamped => None,
        },
        keeping: scan.keeping.into(),
        failure,
        output,
    });
    if let Inventory::Declared(rules) = &scan.run.inventory {
        for rule in rules {
            let rule = id(strings, &rule.0);
            store.rules.push(RuleRowSchema { tool_id, rule });
        }
    }
    for input in &scan.inputs {
        let (path, digest) = (id(strings, &input.spec.0), id(strings, &input.digest.0));
        store.inputs.push(InputRowSchema {
            tool_id,
            path,
            digest,
        });
    }
    for found in &scan.violations {
        let (line, column) = match found.place {
            Place::File => (None, None),
            Place::Line(line) => (Some(line.0), None),
            Place::At(line, column) => (Some(line.0), Some(column.0)),
        };
        store.violations.push(ViolationRowSchema {
            tool_id,
            rule: id(strings, &found.rule.0),
            fingerprint: match found.fingerprint {
                Fingerprinted::Known(print) => Some(print.0),
                Fingerprinted::Unknown => None,
            },
            description: id(strings, &found.message.0),
            path: id(strings, &found.path.0),
            line,
            column,
            level: id(strings, word(found.level).0),
            accepted: matches!(found.suppression, Suppression::Suppressed(_)),
            reasons: match &found.suppression {
                Suppression::Suppressed(why) => Some(id(strings, &why.0)),
                Suppression::Unsuppressed => None,
            },
        });
    }
    let bound = |spread: Spread| match spread {
        Spread::Given(number) => Some(number.0),
        Spread::Absent => None,
    };
    for measured in &scan.measurements {
        store.measurements.push(MeasurementRowSchema {
            tool_id,
            benchmark: id(strings, &measured.benchmark.0),
            measure: id(strings, &measured.measure.0),
            value: measured.value.0,
            lower: bound(measured.lower),
            upper: bound(measured.upper),
        });
    }
}

/// What the store keeps, offered to the conversion with the build that keeps it.
pub(super) struct KeptSchema<'a>(&'a Stored, &'a Build);

impl From<KeptSchema<'_>> for StoreSchema {
    fn from(kept: KeptSchema<'_>) -> Self {
        let KeptSchema(stored, build) = kept;
        let mut strings = StringsSchema::default();
        let mut store = Self {
            build: build.0.to_string(),
            taken: nanoseconds(stored.recorded.taken),
            ..Self::default()
        };
        if let KeptReport::Kept(report) = &stored.report {
            store.head = Some(match &report.head {
                Head::Commit(revision) => id(&mut strings, &revision.0),
                Head::Detached => id(&mut strings, DETACHED),
            });
            for (scan_index, scan) in report.scanned.iter().enumerate() {
                add_scan(&mut store, &mut strings, scan_index, scan);
            }
        }
        for (path, record) in &stored.recorded.files {
            store.files.push(FileRowSchema {
                path: id(&mut strings, &path.0),
                digest: id(&mut strings, &record.digest.0),
                size: record.size.0,
                modified: nanoseconds(record.modified),
            });
        }
        store.strings = strings.texts;
        store
    }
}

/// Converts one failure row together with any `JUnit` test failures belonging to its scan.
fn failure_from(schema: FailureSchema, failures: Vec<TestFailure>) -> Failure {
    match schema {
        FailureSchema::Exited { code, stderr } => Failure::Exited {
            code: Code(code),
            stderr: Tail(stderr.into()),
        },
        FailureSchema::Signalled { stderr } => Failure::Signalled {
            stderr: Tail(stderr.into()),
        },
        FailureSchema::TimedOut { after } => Failure::TimedOut {
            after: Seconds(after),
        },
        FailureSchema::Unstartable { problem } => Failure::Unstartable(Problem(problem.into())),
        FailureSchema::Unreadable { problem, stderr } => Failure::Unreadable {
            problem: Problem(problem.into()),
            stderr: Tail(stderr.into()),
        },
        FailureSchema::TestsFailed => Failure::TestsFailed { failures },
    }
}

/// The violation a row records, its texts read from `text`.
fn violation(
    row: &ViolationRowSchema,
    text: &dyn Fn(u32) -> Option<Box<str>>,
) -> Option<Violation> {
    let written = text(row.level)?;
    Some(Violation {
        path: RepoPath(text(row.path)?),
        place: match (row.line, row.column) {
            (None, None) => Place::File,
            (Some(line), None) => Place::Line(LineNumber(line)),
            (Some(line), Some(column)) => Place::At(LineNumber(line), ColumnNumber(column)),
            (None, Some(_)) => return None,
        },
        tool: ToolId(text(row.tool_id)?),
        rule: RuleId(text(row.rule)?),
        level: level_of(LevelWord(&written))?,
        suppression: if row.accepted {
            Suppression::Suppressed(Justification(match row.reasons {
                Some(why) => text(why)?,
                None => Box::default(),
            }))
        } else {
            Suppression::Unsuppressed
        },
        message: MessageText(text(row.description)?),
        fingerprint: row.fingerprint.map_or(Fingerprinted::Unknown, |print| {
            Fingerprinted::Known(Fingerprint(print))
        }),
    })
}

/// The scans the rows of `store` record, in the order of `tools`.
fn scans(
    tools: Vec<ToolRowSchema>,
    test_failure_rows: Vec<TestFailureRowSchema>,
    rule_rows: &[RuleRowSchema],
    input_rows: &[InputRowSchema],
    violation_rows: &[ViolationRowSchema],
    measurement_rows: &[MeasurementRowSchema],
    text: &dyn Fn(u32) -> Option<Box<str>>,
) -> Option<Vec<Scanned>> {
    let mut violations: BTreeMap<u32, Vec<Violation>> = BTreeMap::new();
    for row in violation_rows {
        violations
            .entry(row.tool_id)
            .or_default()
            .push(violation(row, text)?);
    }
    let mut rules: BTreeMap<u32, BTreeSet<RuleId>> = BTreeMap::new();
    for row in rule_rows {
        let _: bool = rules
            .entry(row.tool_id)
            .or_default()
            .insert(RuleId(text(row.rule)?));
    }
    let mut inputs: BTreeMap<u32, Vec<NamedInput>> = BTreeMap::new();
    for row in input_rows {
        inputs.entry(row.tool_id).or_default().push(NamedInput {
            spec: Pathspec(text(row.path)?),
            digest: Digest(text(row.digest)?),
        });
    }
    let mut measurements: BTreeMap<u32, Vec<Measurement>> = BTreeMap::new();
    for row in measurement_rows {
        let bound =
            |value: Option<f64>| value.map_or(Spread::Absent, |value| Spread::Given(Number(value)));
        measurements
            .entry(row.tool_id)
            .or_default()
            .push(Measurement {
                benchmark: BenchmarkName(text(row.benchmark)?),
                measure: MeasureName(text(row.measure)?),
                value: Number(row.value),
                lower: bound(row.lower),
                upper: bound(row.upper),
            });
    }
    let mut junit_by_scan: BTreeMap<usize, Vec<TestFailure>> = BTreeMap::new();
    for row in test_failure_rows {
        junit_by_scan
            .entry(row.scan)
            .or_default()
            .push(TestFailure::from(row));
    }
    let mut scanned = Vec::with_capacity(tools.len());
    for (scan_index, row) in tools.into_iter().enumerate() {
        let (status, failure_output) = match row.failure {
            None => (Status::Completed, FailureOutput::Unavailable),
            Some(failure) => {
                let test_cases = if matches!(failure, FailureSchema::TestsFailed) {
                    junit_by_scan.remove(&scan_index).unwrap_or_default()
                } else {
                    Vec::new()
                };
                (
                    Status::Failed(failure_from(failure, test_cases)),
                    row.output.into(),
                )
            }
        };
        // A failed run holds no rows: the rows of its tool are those of the completed run kept beside it.
        let failed = matches!(status, Status::Failed(_));
        let found = if failed {
            Vec::new()
        } else {
            violations.remove(&row.tool_id).unwrap_or_default()
        };
        // A run said which rules it evaluated when `rules` holds any of its.
        let declared = if failed {
            None
        } else {
            rules.remove(&row.tool_id)
        };
        scanned.push(Scanned {
            failure_output,
            run: Run {
                tool: ToolId(text(row.tool_id)?),
                status,
                inventory: declared.map_or(Inventory::Undeclared, Inventory::Declared),
                reported: found.iter().map(|found| found.rule.clone()).collect(),
            },
            violations: found,
            stamp: match row.inputs_digest {
                Some(stamp) => Stamped::Digested(Digest(text(stamp)?)),
                None => Stamped::Unstamped,
            },
            inputs: if failed {
                Vec::new()
            } else {
                inputs.remove(&row.tool_id).unwrap_or_default()
            },
            measurements: if failed {
                Vec::new()
            } else {
                measurements.remove(&row.tool_id).unwrap_or_default()
            },
            keeping: row.keeping.into(),
        });
    }
    if !junit_by_scan.is_empty() {
        return None;
    }
    Some(scanned)
}

impl TryFrom<StoreSchema> for Stored {
    type Error = ();

    fn try_from(store: StoreSchema) -> Result<Self, Self::Error> {
        let strings = store.strings;
        let text = |at: u32| -> Option<Box<str>> {
            Some(
                strings
                    .get(usize::try_from(at).ok()?)? // tastemaker-ignore[idiomatic.arch/no-ok-on-result]: a place past what usize holds names no text, and a row naming none refuses the whole store
                    .as_str()
                    .into(),
            )
        };
        let report = match store.head {
            None => {
                if !store.test_failures.is_empty() {
                    return Err(());
                }
                KeptReport::Nothing
            }
            Some(head) => {
                let head = text(head).ok_or(())?;
                KeptReport::Kept(Arc::new(Report {
                    head: if *head == *DETACHED {
                        Head::Detached
                    } else {
                        Head::Commit(Revision(head))
                    },
                    scanned: scans(
                        store.tools,
                        store.test_failures,
                        &store.rules,
                        &store.inputs,
                        &store.violations,
                        &store.measurements,
                        &text,
                    )
                    .ok_or(())?,
                }))
            }
        };
        let mut files = BTreeMap::new();
        for row in &store.files {
            drop(files.insert(
                RepoPath(text(row.path).ok_or(())?),
                FileRecord {
                    size: Size(row.size),
                    modified: Moment(u128::from(row.modified)),
                    digest: Digest(text(row.digest).ok_or(())?),
                },
            ));
        }
        Ok(Self {
            report,
            recorded: Recorded {
                files,
                taken: Moment(u128::from(store.taken)),
            },
        })
    }
}

/// One failed scan's retained evidence, bound to its position and tool identity.
#[derive(Clone, Debug, PartialEq, Serialize)]
struct DiagnosticSchema {
    /// Position in this report; retained and current runs can share a tool name.
    scan: usize,
    /// Exact configured tool identifier.
    tool: String,
    /// Exact failure details.
    failure: FailureSchema,
    /// Whether complete streams were retained.
    output: OutputSchema,
}

/// A portable diagnostic artifact bound to the exact bytes of the check store.
#[derive(Serialize)]
struct FailureArtifactSchema {
    /// Executing Asymptote build identity.
    build: String,
    /// Product revision, detached marker, or no report.
    head: Option<String>,
    /// BLAKE3 of the exact companion store bytes, binding all recorded inputs.
    store_digest: String,
    /// Only failures belonging to this check, never retained older failures.
    failures: Vec<DiagnosticSchema>,
    /// Failing test cases from current `JUnit` scans; omitted when none exist.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    test_failures: Vec<TestFailureRowSchema>,
}

/// Full failures from this check only; an empty list replaces any earlier check's failures.
pub(super) fn diagnostic_artifact(
    stored: &Stored,
    build: &Build,
    bytes: &[u8],
) -> Result<Vec<u8>, serde_json::Error> {
    let mut failures = Vec::new();
    let mut test_failures = Vec::new();
    let head = match &stored.report {
        KeptReport::Nothing => None,
        KeptReport::Kept(report) => {
            for (scan, scanned) in report.scanned.iter().enumerate() {
                if scanned.keeping != Keeping::Current {
                    continue;
                }
                let Status::Failed(failure) = &scanned.run.status else {
                    continue;
                };
                if let Failure::TestsFailed {
                    failures: test_cases,
                } = failure
                {
                    for item in test_cases {
                        test_failures.push(TestFailureRowSchema::from((scan, item)));
                    }
                }
                failures.push(DiagnosticSchema {
                    scan,
                    tool: scanned.run.tool.0.to_string(),
                    failure: failure.into(),
                    output: (&scanned.failure_output).into(),
                });
            }
            Some(match &report.head {
                Head::Commit(revision) => revision.0.to_string(),
                Head::Detached => DETACHED.to_owned(),
            })
        }
    };
    serde_json::to_vec_pretty(&FailureArtifactSchema {
        build: build.0.to_string(),
        head,
        store_digest: blake3::hash(bytes).to_hex().to_string(),
        failures,
        test_failures,
    })
}

/// What the store's bytes hold; bytes that do not decode as a store, have trailing bytes, were written by another
/// build, or whose rows name a text or scan they do not hold, are refused with the reason.
pub(super) fn read(bytes: &[u8], build: &Build) -> Result<Stored, CheckStorePostcardError> {
    // Verify before decoding. A changed float or string index can still be valid postcard.
    let (payload, checksum) = bytes
        .split_last_chunk::<{ blake3::OUT_LEN }>()
        .ok_or(CheckStorePostcardError::Damaged)?;
    if blake3::hash(payload).as_bytes() != checksum {
        return Err(CheckStorePostcardError::Damaged);
    }
    let (store, remaining) = postcard::take_from_bytes::<StoreSchema>(payload)
        .map_err(CheckStorePostcardError::Undecodable)?;
    if !remaining.is_empty() {
        return Err(CheckStorePostcardError::Damaged);
    }
    if *store.build != *build.0 {
        return Err(CheckStorePostcardError::OtherBuild);
    }
    Stored::try_from(store).map_err(|()| CheckStorePostcardError::Unnamed)
}

/// The store's bytes for `stored`, kept by `build`.
pub(super) fn write(stored: &Stored, build: &Build) -> Result<Vec<u8>, postcard::Error> {
    encode(&StoreSchema::from(KeptSchema(stored, build)))
}

/// Bind the checksum to the same atomic replacement as the payload.
fn encode(schema: &StoreSchema) -> Result<Vec<u8>, postcard::Error> {
    let mut bytes = postcard::to_allocvec(schema)?;
    bytes.extend_from_slice(blake3::hash(&bytes).as_bytes());
    Ok(bytes)
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
