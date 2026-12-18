//! The store's tables carry a checked product back whole, each text once, and a store whose rows name a text it does
//! not hold is refused.
use super::super::errors::CheckStorePostcardError;
use super::{KeptSchema, StoreSchema};
use crate::cases::{Case, CaseName, Expect, Selection, Word, run};
use crate::outbound::check_store::fixtures::fake::checked;
use crate::outbound::check_store::types::{Build, KeptReport, Stored};
use asymptote_values::domain::judgement::types::{
    Code, Failure as RunFailure, Problem, Tail, TestClass, TestFailure, TestLocation, TestName,
    TestOutcome,
};
use asymptote_values::domain::manifest::types::Seconds;
use asymptote_values::domain::reports::service::failed;
use asymptote_values::domain::reports::types::{FailureOutput, Keeping, Stamped};
use asymptote_values::domain::violations::types::{LineNumber, MessageText, RepoPath, ToolId};

#[derive(Clone, Copy, Debug)]
enum Question {
    /// Whether a checked product, its violations, inputs and file records among it, reads back as written.
    RoundTrip,
    /// Complete failure details and streams survive round-trip in the single store schema.
    Diagnostics,
    /// Empty observed streams remain captured empty.
    EmptyDiagnostics,
    /// Structured `JUnit` test failures survive round-trip in the single store schema.
    JunitDiagnostics,
    /// Whether every text of the store is held once.
    Once,
    /// Whether a store whose texts were dropped is refused.
    Unnamed,
    /// Whether the store a failing check left, a failed run beside the completed run it replaced, reads back as written.
    AfterFailure,
    /// Bytes that are no store.
    NoStore,
    /// A store another build wrote, read as this build's.
    OtherBuild,
    /// A store whose rows name the texts it dropped.
    Dropped,
    /// A store that lost its last byte.
    Truncated,
    /// A store with an extra trailing byte.
    Extra,
}
type Input = Question;
type Value = bool;
/// `read`'s refusal of the bytes a row damaged.
type Failure = CheckStorePostcardError;
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("failure_streams_and_exact_identity_round_trip"),
        word: Word::Succeeds,
        input: || Question::Diagnostics,
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("observed_empty_streams_are_not_unavailable"),
        word: Word::Succeeds,
        input: || Question::EmptyDiagnostics,
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("junit_test_failures_round_trip_through_store"),
        word: Word::Succeeds,
        input: || Question::JunitDiagnostics,
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("a_checked_product_reads_back_as_written"),
        word: Word::Succeeds,
        input: || Question::RoundTrip,
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("every_text_is_held_once"),
        word: Word::Succeeds,
        input: || Question::Once,
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("a_store_whose_rows_name_an_absent_text_is_refused"),
        word: Word::Succeeds,
        input: || Question::Unnamed,
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("a_store_kept_after_a_failing_run_reads_back_as_written"),
        word: Word::Succeeds,
        input: || Question::AfterFailure,
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("bytes_that_are_no_store_are_undecodable"),
        word: Word::Refuses,
        input: || Question::NoStore,
        expect: Expect::Refusal(|error| {
            selected(matches!(error, CheckStorePostcardError::Undecodable(_)))
        }),
    },
    Case {
        name: CaseName("a_store_another_build_wrote_is_that_builds"),
        word: Word::Refuses,
        input: || Question::OtherBuild,
        expect: Expect::Refusal(|error| {
            selected(matches!(error, CheckStorePostcardError::OtherBuild))
        }),
    },
    Case {
        name: CaseName("a_store_whose_rows_name_dropped_texts_is_unnamed"),
        word: Word::Refuses,
        input: || Question::Dropped,
        expect: Expect::Refusal(|error| {
            selected(matches!(error, CheckStorePostcardError::Unnamed))
        }),
    },
    Case {
        name: CaseName("a_truncated_store_does_not_decode"),
        word: Word::Refuses,
        input: || Question::Truncated,
        expect: Expect::Refusal(|error| {
            selected(matches!(error, CheckStorePostcardError::Undecodable(_)))
        }),
    },
    Case {
        name: CaseName("a_byte_after_the_store_is_damage"),
        word: Word::Refuses,
        input: || Question::Extra,
        expect: Expect::Refusal(|error| {
            selected(matches!(error, CheckStorePostcardError::Damaged))
        }),
    },
];

/// The row's selection from whether the error is the variant it names.
const fn selected(matched: bool) -> Selection {
    if matched {
        Selection::Matches
    } else {
        Selection::Differs
    }
}

fn subject(question: Input) -> Result<Value, Failure> {
    if matches!(
        question,
        Question::Diagnostics | Question::EmptyDiagnostics | Question::JunitDiagnostics
    ) {
        return diagnostics(question);
    }
    if matches!(
        question,
        Question::NoStore
            | Question::OtherBuild
            | Question::Dropped
            | Question::Truncated
            | Question::Extra
    ) {
        return damaged(question).map(|_read| true);
    }
    let stored = if matches!(question, Question::AfterFailure) {
        // The failing run is current, and the completed run it replaced is retained beside it.
        let mut stored = checked();
        let KeptReport::Kept(report) = &mut stored.report else {
            panic!("the checked product keeps a report");
        };
        let report = std::sync::Arc::make_mut(report);
        for scan in &mut report.scanned {
            scan.keeping = Keeping::Retained;
        }
        report.scanned.push(failed(
            &ToolId("lint".into()),
            RunFailure::Exited {
                code: Code(1),
                stderr: Tail("the tool failed".into()),
            },
        ));
        stored
    } else {
        checked()
    };
    let build = Build("build-1".into());
    let bytes = super::write(&stored, &build).expect("the fixture is written and read back");
    let read: StoreSchema =
        postcard::from_bytes(&bytes).expect("the fixture is written and read back");
    match question {
        Question::RoundTrip | Question::AfterFailure => {
            // Read back and written again, the store is the same value and bytes: nothing changes shape on the way.
            let again = Stored::try_from(read).expect("the store reads back");
            let rewritten =
                super::write(&again, &build).expect("the fixture is written and read back");
            Ok(again == stored && rewritten == bytes)
        }
        Question::Diagnostics | Question::EmptyDiagnostics | Question::JunitDiagnostics => {
            diagnostics(question)
        }
        Question::NoStore
        | Question::OtherBuild
        | Question::Dropped
        | Question::Truncated
        | Question::Extra => damaged(question).map(|_read| true),
        Question::Once => {
            let texts = read.strings.len();
            let distinct: std::collections::BTreeSet<&String> = read.strings.iter().collect();
            Ok(texts > 0 && distinct.len() == texts)
        }
        Question::Unnamed => Ok(Stored::try_from(StoreSchema {
            strings: Vec::new(),
            ..read
        }) == Err(())),
    }
}

/// Exercise the single canonical store codec across failure variants and captured streams.
fn diagnostics(question: Question) -> Result<Value, Failure> {
    use asymptote_values::domain::renames::types::Head;
    use asymptote_values::domain::reports::types::{DiagnosticText, Digest, Report};
    let scanned = match question {
        Question::JunitDiagnostics => {
            let mut scan = failed(
                &ToolId("junit".into()),
                RunFailure::TestsFailed {
                    failures: vec![
                        TestFailure {
                            classname: TestClass("pkg.auth".into()),
                            name: TestName("test_login".into()),
                            location: TestLocation::Line(
                                RepoPath("tests/auth.py".into()),
                                LineNumber(42),
                            ),
                            outcome: TestOutcome::Failure,
                            message: MessageText("expected 200".into()),
                            detail: Tail("assert 401 == 200".into()),
                        },
                        TestFailure {
                            classname: TestClass("pkg.db".into()),
                            name: TestName("test_connect".into()),
                            location: TestLocation::File(RepoPath("tests/db.py".into())),
                            outcome: TestOutcome::Error,
                            message: MessageText("timeout".into()),
                            detail: Tail(String::new().into()),
                        },
                        TestFailure {
                            classname: TestClass(String::new().into()),
                            name: TestName("test_unknown".into()),
                            location: TestLocation::Unknown,
                            outcome: TestOutcome::Failure,
                            message: MessageText(String::new().into()),
                            detail: Tail(String::new().into()),
                        },
                    ],
                },
            );
            scan.failure_output = FailureOutput::Captured {
                stdout: DiagnosticText("<testsuite/>".into()),
                stderr: DiagnosticText(String::new().into()),
                inputs: Stamped::Digested(Digest("junit-fingerprint".into())),
            };
            vec![scan]
        }
        Question::EmptyDiagnostics => {
            let mut scan = failed(
                &ToolId("stdout-only".into()),
                RunFailure::Unreadable {
                    problem: Problem("exact decoder refusal".into()),
                    stderr: Tail("last line".into()),
                },
            );
            scan.failure_output = FailureOutput::Captured {
                stdout: DiagnosticText(String::new().into()),
                stderr: DiagnosticText(String::new().into()),
                inputs: Stamped::Unstamped,
            };
            vec![scan]
        }
        Question::Diagnostics => {
            let mut unreadable = failed(
                &ToolId("stdout-only".into()),
                RunFailure::Unreadable {
                    problem: Problem("exact decoder refusal".into()),
                    stderr: Tail("last line".into()),
                },
            );
            unreadable.failure_output = FailureOutput::Captured {
                stdout: DiagnosticText("first diagnostic\n".repeat(400).into()),
                stderr: DiagnosticText("early error\n".repeat(400).into()),
                inputs: Stamped::Digested(Digest("command-and-input-fingerprint".into())),
            };
            let signalled = failed(
                &ToolId("killed".into()),
                RunFailure::Signalled {
                    stderr: Tail("terminated".into()),
                },
            );
            let timed_out = failed(
                &ToolId("slow".into()),
                RunFailure::TimedOut { after: Seconds(30) },
            );
            let unstartable = failed(
                &ToolId("missing".into()),
                RunFailure::Unstartable(Problem("not found".into())),
            );
            vec![unreadable, signalled, timed_out, unstartable]
        }
        Question::RoundTrip
        | Question::AfterFailure
        | Question::Once
        | Question::Unnamed
        | Question::NoStore
        | Question::OtherBuild
        | Question::Dropped
        | Question::Truncated
        | Question::Extra => panic!("a diagnostic case is required"),
    };
    let stored = Stored {
        report: KeptReport::Kept(std::sync::Arc::new(Report {
            head: Head::Detached,
            scanned,
        })),
        ..Stored::default()
    };
    let build = Build("capture-build".into());
    let bytes = super::write(&stored, &build).expect("the fixture is written and read back");
    Ok(super::read(&bytes, &build).is_ok_and(|read| read == stored))
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}

/// What `read` answers for the bytes of the checked product beside a failed run, damaged as `question` says.
fn damaged(question: Question) -> Result<Stored, Failure> {
    let build = Build("build-1".into());
    let mut stored = checked();
    if let KeptReport::Kept(report) = &mut stored.report {
        std::sync::Arc::make_mut(report).scanned.push(failed(
            &ToolId("broken".into()),
            RunFailure::Exited {
                code: Code(2),
                stderr: Tail("the tool failed".into()),
            },
        ));
    }
    let mut bytes = super::write(&stored, &build).expect("the fixture is written and read back");
    let mut reader = build.clone();
    match question {
        Question::NoStore => bytes = vec![0xff; 4],
        Question::OtherBuild => reader = Build("build-2".into()),
        Question::Dropped => {
            bytes = postcard::to_allocvec(&StoreSchema {
                strings: Vec::new(),
                ..StoreSchema::from(KeptSchema(&stored, &build))
            })
            .expect("the fixture is written and read back");
        }
        Question::Truncated => drop(bytes.pop()),
        Question::Extra => bytes.push(1),
        Question::RoundTrip
        | Question::Diagnostics
        | Question::EmptyDiagnostics
        | Question::JunitDiagnostics
        | Question::Once
        | Question::Unnamed
        | Question::AfterFailure => panic!("a damaged store is required"),
    }
    super::read(&bytes, &reader)
}

#[test]
fn refuses() {
    run(CASES, Word::Refuses, subject);
}
