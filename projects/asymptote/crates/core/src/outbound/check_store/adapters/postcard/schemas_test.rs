//! The store's tables carry a checked product back whole, each text once, and a store whose rows name an absent text
//! or invalid scan is refused.
use super::super::errors::CheckStorePostcardError;
use super::{KeptSchema, StoreSchema, TestFailureRowSchema};
use crate::cases::{Case, CaseName, Expect, Selection, Word, run};
use crate::outbound::check_store::fixtures::fake::checked;
use crate::outbound::check_store::types::{Build, KeptReport, Stored};
use asymptote_values::domain::judgement::types::{
    Code, Failure as RunFailure, Problem, Status, Tail, TestClass, TestFailure, TestLocation,
    TestName, TestOutcome,
};
use asymptote_values::domain::manifest::types::Seconds;
use asymptote_values::domain::renames::types::Head;
use asymptote_values::domain::reports::service::failed;
use asymptote_values::domain::reports::types::{
    DiagnosticText, Digest, FailureOutput, Keeping, Report, Scanned, Stamped,
};
use asymptote_values::domain::violations::types::{LineNumber, MessageText, RepoPath, ToolId};

#[derive(Clone, Copy, Debug)]
enum Diagnostic {
    /// Complete failure details and streams survive round-trip across failure variants.
    AllFailures,
    /// Empty observed streams remain captured empty.
    EmptyStreams,
    /// Multi-scan report with `Completed` (0), `Exited` (1), and two distinct `TestsFailed` scans (2, 3).
    JunitMultiScan,
}

#[derive(Clone, Copy, Debug)]
enum Damage {
    /// Bytes that are no store.
    NoStore,
    /// A store another build wrote, read as this build's.
    OtherBuild,
    /// A store whose rows name the texts it dropped.
    Dropped,
    /// A `test_failures` row pointing at `Some(scan_index)` (0=completed, 1=exited, 2=past tools) or `None` (`head: None`).
    Orphan(Option<usize>),
    /// A store that lost its last byte.
    Truncated,
    /// A store with an extra trailing byte.
    Extra,
}

#[derive(Clone, Copy, Debug)]
enum Question {
    /// A checked product reads back as written.
    RoundTrip,
    /// Diagnostic round-trip cases.
    Diagnostic(Diagnostic),
    /// Every text of the store is held once.
    Once,
    /// A store whose texts were dropped is refused.
    Unnamed,
    /// A failed run beside the retained completed run it replaced reads back as written.
    AfterFailure,
    /// Damaged or invalid store cases refused by `read`.
    Damaged(Damage),
}

use Damage::{Dropped, Extra, NoStore, Orphan, OtherBuild, Truncated};
use Diagnostic::{AllFailures, EmptyStreams, JunitMultiScan};
use Question::{AfterFailure, Damaged, Diagnostic as Diag, Once, RoundTrip, Unnamed};

type Input = Question;
type Value = bool;
/// `read`'s refusal of the bytes a row damaged.
type Failure = CheckStorePostcardError;

/// The row's selection from whether the error is the variant it names.
const fn selected(matched: bool) -> Selection {
    if matched {
        Selection::Matches
    } else {
        Selection::Differs
    }
}
/// A `Word::Succeeds` row expecting `true`.
const fn ok(name: &'static str, input: fn() -> Input) -> Case<Input, Value, Failure> {
    Case {
        name: CaseName(name),
        word: Word::Succeeds,
        input,
        expect: Expect::Value(true),
    }
}
/// A `Word::Refuses` row expecting the selected refusal.
const fn refuses_as(
    name: &'static str,
    input: fn() -> Input,
    expect: fn(&Failure) -> Selection,
) -> Case<Input, Value, Failure> {
    Case {
        name: CaseName(name),
        word: Word::Refuses,
        input,
        expect: Expect::Refusal(expect),
    }
}
/// A `Word::Refuses` row expecting `CheckStorePostcardError::Unnamed`.
const fn unnamed(name: &'static str, input: fn() -> Input) -> Case<Input, Value, Failure> {
    refuses_as(name, input, |error| {
        selected(matches!(error, CheckStorePostcardError::Unnamed))
    })
}
/// A `Word::Refuses` row expecting `CheckStorePostcardError::Undecodable`.
const fn undecodable(name: &'static str, input: fn() -> Input) -> Case<Input, Value, Failure> {
    refuses_as(name, input, |error| {
        selected(matches!(error, CheckStorePostcardError::Undecodable(_)))
    })
}

const CASES: &[Case<Input, Value, Failure>] = &[
    ok("failure_streams_round_trip", || Diag(AllFailures)),
    ok("empty_streams_stay_captured", || Diag(EmptyStreams)),
    ok("multi_scan_junit_indices", || Diag(JunitMultiScan)),
    ok("checked_product_reads_back_as_written", || RoundTrip),
    ok("every_text_is_held_once", || Once),
    ok("absent_text_is_refused", || Unnamed),
    ok("after_failing_run_reads_back_as_written", || AfterFailure),
    undecodable("no_store_is_undecodable", || Damaged(NoStore)),
    refuses_as(
        "other_build_store_is_refused",
        || Damaged(OtherBuild),
        |error| selected(matches!(error, CheckStorePostcardError::OtherBuild)),
    ),
    unnamed("dropped_texts_are_unnamed", || Damaged(Dropped)),
    unnamed("orphan_past_tools_unnamed", || Damaged(Orphan(Some(2)))),
    unnamed("orphan_on_completed_unnamed", || Damaged(Orphan(Some(0)))),
    unnamed("orphan_on_exited_unnamed", || Damaged(Orphan(Some(1)))),
    unnamed("orphan_without_head_unnamed", || Damaged(Orphan(None))),
    undecodable("truncated_store_is_undecodable", || Damaged(Truncated)),
    refuses_as(
        "trailing_byte_is_damage",
        || Damaged(Extra),
        |error| selected(matches!(error, CheckStorePostcardError::Damaged)),
    ),
];

/// Builds a `TestFailure` fixture.
fn test_case(name: &str, loc: TestLocation, outcome: TestOutcome, msg: &str) -> TestFailure {
    TestFailure {
        classname: TestClass(if msg.is_empty() { "" } else { "pkg.suite" }.into()),
        name: TestName(name.into()),
        location: loc,
        outcome,
        message: MessageText(msg.into()),
        detail: Tail(if msg.is_empty() { "" } else { "detail" }.into()),
    }
}

/// Builds a failed scan for `tool`.
fn fail(tool: &str, failure: RunFailure) -> Scanned {
    failed(&ToolId(tool.into()), failure)
}

/// Builds a captured `FailureOutput`.
fn captured(stdout: String, stderr: String, digest: Option<&str>) -> FailureOutput {
    FailureOutput::Captured {
        stdout: DiagnosticText(stdout.into()),
        stderr: DiagnosticText(stderr.into()),
        inputs: digest.map_or(Stamped::Unstamped, |hex| {
            Stamped::Digested(Digest(hex.into()))
        }),
    }
}

fn subject(question: Input) -> Result<Value, Failure> {
    let build = Build("build-1".into());
    match question {
        Diag(kind) => diagnostics(kind),
        Damaged(kind) => damaged(kind).map(|_read| true),
        RoundTrip | AfterFailure | Once | Unnamed => {
            let mut stored = checked();
            if matches!(question, AfterFailure) {
                let KeptReport::Kept(report) = &mut stored.report else {
                    panic!("the checked product keeps a report");
                };
                let report = std::sync::Arc::make_mut(report);
                for scan in &mut report.scanned {
                    scan.keeping = Keeping::Retained;
                }
                report.scanned.push(fail(
                    "lint",
                    RunFailure::Exited {
                        code: Code(1),
                        stderr: Tail("the tool failed".into()),
                    },
                ));
            }
            let bytes = super::write(&stored, &build).expect("written");
            let read: StoreSchema = postcard::from_bytes(&bytes).expect("decoded");
            match question {
                RoundTrip | AfterFailure => {
                    let again = Stored::try_from(read).expect("the store reads back");
                    let rewritten = super::write(&again, &build).expect("rewritten");
                    Ok(again == stored && rewritten == bytes)
                }
                Once => {
                    let texts = read.strings.len();
                    let distinct: std::collections::BTreeSet<&String> =
                        read.strings.iter().collect();
                    Ok(texts > 0 && distinct.len() == texts)
                }
                Unnamed => Ok(Stored::try_from(StoreSchema {
                    strings: Vec::new(),
                    ..read
                }) == Err(())),
                Diag(_) | Damaged(_) => panic!("handled above"),
            }
        }
    }
}

/// Exercise the single canonical store codec across failure variants and captured streams.
fn diagnostics(kind: Diagnostic) -> Result<Value, Failure> {
    let unreadable = |output| {
        let mut scan = fail(
            "stdout-only",
            RunFailure::Unreadable {
                problem: Problem("exact decoder refusal".into()),
                stderr: Tail("last line".into()),
            },
        );
        scan.failure_output = output;
        scan
    };
    let scanned = match kind {
        JunitMultiScan => {
            let KeptReport::Kept(base) = checked().report else {
                panic!("the checked product keeps a report");
            };
            let mut unit = fail(
                "unit",
                RunFailure::TestsFailed {
                    failures: vec![test_case(
                        "test_login",
                        TestLocation::Line(RepoPath("tests/auth.py".into()), LineNumber(42)),
                        TestOutcome::Failure,
                        "expected 200",
                    )],
                },
            );
            unit.failure_output = captured(
                "<testsuite/>".to_owned(),
                String::new(),
                Some("junit-fingerprint"),
            );
            let integration = fail(
                "integration",
                RunFailure::TestsFailed {
                    failures: vec![
                        test_case(
                            "test_connect",
                            TestLocation::File(RepoPath("tests/db.py".into())),
                            TestOutcome::Error,
                            "timeout",
                        ),
                        test_case(
                            "test_unknown",
                            TestLocation::Unknown,
                            TestOutcome::Failure,
                            "",
                        ),
                    ],
                },
            );
            vec![
                base.scanned[0].clone(),
                fail(
                    "clippy",
                    RunFailure::Exited {
                        code: Code(101),
                        stderr: Tail("compile error".into()),
                    },
                ),
                unit,
                integration,
            ]
        }
        EmptyStreams => vec![unreadable(captured(String::new(), String::new(), None))],
        AllFailures => vec![
            unreadable(captured(
                "first diagnostic\n".repeat(400),
                "early error\n".repeat(400),
                Some("command-and-input-fingerprint"),
            )),
            fail(
                "killed",
                RunFailure::Signalled {
                    stderr: Tail("terminated".into()),
                },
            ),
            fail("slow", RunFailure::TimedOut { after: Seconds(30) }),
            fail(
                "missing",
                RunFailure::Unstartable(Problem("not found".into())),
            ),
        ],
    };
    let stored = Stored {
        report: KeptReport::Kept(std::sync::Arc::new(Report {
            head: Head::Detached,
            scanned,
        })),
        ..Stored::default()
    };
    let build = Build("capture-build".into());
    let bytes = super::write(&stored, &build).expect("written");
    let loaded = super::read(&bytes, &build)?;
    if matches!(kind, JunitMultiScan) {
        let KeptReport::Kept(report) = &loaded.report else {
            return Ok(false);
        };
        let names = |idx: usize| {
            if let Status::Failed(RunFailure::TestsFailed { failures }) =
                &report.scanned[idx].run.status
            {
                failures
                    .iter()
                    .map(|item| item.name.0.as_ref())
                    .collect::<Vec<_>>()
            } else {
                Vec::new()
            }
        };
        let bound = report.scanned.len() == 4
            && report.scanned[0].run.status == Status::Completed
            && matches!(
                report.scanned[1].run.status,
                Status::Failed(RunFailure::Exited { .. })
            )
            && names(2) == ["test_login"]
            && names(3) == ["test_connect", "test_unknown"];
        return Ok(bound && loaded == stored);
    }
    Ok(loaded == stored)
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}

/// What `read` answers for the bytes of the checked product beside a failed run, damaged as `kind` says.
fn damaged(kind: Damage) -> Result<Stored, Failure> {
    let build = Build("build-1".into());
    let mut stored = checked();
    if let KeptReport::Kept(report) = &mut stored.report {
        std::sync::Arc::make_mut(report).scanned.push(fail(
            "broken",
            RunFailure::Exited {
                code: Code(2),
                stderr: Tail("the tool failed".into()),
            },
        ));
    }
    let encode = |schema: &StoreSchema| postcard::to_allocvec(schema).expect("encoded");
    let mut bytes = super::write(&stored, &build).expect("written");
    let mut reader = build.clone();
    match kind {
        NoStore => bytes = vec![0xff; 4],
        OtherBuild => reader = Build("build-2".into()),
        Dropped => {
            bytes = encode(&StoreSchema {
                strings: Vec::new(),
                ..StoreSchema::from(KeptSchema(&stored, &build))
            });
        }
        Orphan(target) => {
            let source = target.map_or_else(Stored::default, |_| stored);
            let mut schema = StoreSchema::from(KeptSchema(&source, &build));
            let row = test_case("orphan", TestLocation::Unknown, TestOutcome::Failure, "");
            schema
                .test_failures
                .push(TestFailureRowSchema::from((target.unwrap_or(0), &row)));
            bytes = encode(&schema);
        }
        Truncated => drop(bytes.pop()),
        Extra => bytes.push(1),
    }
    super::read(&bytes, &reader)
}

#[test]
fn refuses() {
    run(CASES, Word::Refuses, subject);
}
