//! Behavioral unit tests for the `query run` SDK entry.

use super::errors::RunError;
use super::interface::RunEntryServicePort as _;
use super::types::{
    BatchBytes, BatchPath, FileFindings, FileIndex, ProfileRecording, ProviderDescriptor,
    ProviderName, ProviderRegistry, RecordedProfile, RunReport, RunRequest, SourceFile,
};
use crate::cases::{self, Case, CaseName, Expect, Word};
use core::convert::Infallible;
use ryo_engine::execute::interface::ExecuteServicePort;
use ryo_engine::execute::types::{FileHits, FileInput};
use ryo_language::connection::errors::WalkError;
use ryo_language::{KindBits, Offset};
use ryo_operators::direct_match::schema::{
    DirectHit, ExecutionProfile, NodeIdentity, RuleOrdinal,
};
use ryo_query::inbound::use_cases::query::errors::QueryError;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::inbound::use_cases::query::types::{QueryReport, QueryRequest};

/// Input request tested by `CASES`.
type Input = RunRequest;
/// Success report produced by `RunEntryServicePort`.
type Value = RunReport;
/// Failure returned by `RunEntryServicePort`.
type Failure = RunError;

/// Deterministic execution engine double for SDK entry tests.
struct SampleEngine;

impl ExecuteServicePort for SampleEngine {
    fn new_profile(&self) -> ExecutionProfile {
        ExecutionProfile::default()
    }

    fn execute(&mut self, file: FileInput<'_>) -> Result<FileHits, WalkError> {
        if <&[u8]>::from(file.source).is_empty() {
            return Err(WalkError::Rejected);
        }
        Ok(FileHits {
            hits: vec![DirectHit {
                rule: RuleOrdinal(0),
                id: NodeIdentity {
                    start: Offset::from(0_u32),
                    end: Offset::from(4_u32),
                    kind: KindBits::from(1_u16),
                },
                start: Offset::from(0_u32),
                end: Offset::from(4_u32),
            }],
        })
    }

    fn execute_profiled(
        &mut self,
        file: FileInput<'_>,
        profile: &mut ExecutionProfile,
    ) -> Result<FileHits, WalkError> {
        profile.files_seen.0 += 1;
        self.execute(file)
    }
}

/// Workflow double that always fails with a walk error.
struct FailingQueryWorkflow;

impl QueryUseCase for FailingQueryWorkflow {
    fn query(&mut self, request: QueryRequest) -> Result<QueryReport, QueryError> {
        let file_count = request.files.len();
        if file_count == 0 {
            return Err(QueryError::EmptyFiles);
        }
        Err(QueryError::Walk(WalkError::Unsupported))
    }
}

/// Entry test rows covering valid batch execution, boundary refusals, and workflow failures.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("runs_structural_batch"),
        word: Word::Succeeds,
        input: valid_request,
        expect: Expect::Value(expected_report),
    },
    Case {
        name: CaseName("refuses_empty_batch"),
        word: Word::Refuses,
        input: empty_request,
        expect: Expect::Error(empty_files_error),
    },
    Case {
        name: CaseName("refuses_blank_file_path"),
        word: Word::Refuses,
        input: blank_path_request,
        expect: Expect::Error(blank_path_error),
    },
    Case {
        name: CaseName("propagates_workflow_failure"),
        word: Word::Fails,
        input: valid_request,
        expect: Expect::Error(workflow_walk_error),
    },
];

/// Valid SDK batch request.
fn valid_request() -> Input {
    RunRequest {
        files: vec![SourceFile {
            path: BatchPath(String::from("sample.txt")),
            source: BatchBytes(b"body".to_vec()),
        }],
        recording: ProfileRecording::Off,
    }
}

/// Empty SDK batch request.
fn empty_request() -> Input {
    RunRequest {
        files: Vec::new(),
        recording: ProfileRecording::Off,
    }
}

/// SDK batch request with a blank file path.
fn blank_path_request() -> Input {
    RunRequest {
        files: vec![SourceFile {
            path: BatchPath(String::from("  ")),
            source: BatchBytes(b"body".to_vec()),
        }],
        recording: ProfileRecording::Off,
    }
}

/// Expected empty-files error.
fn empty_files_error() -> Failure {
    RunError::EmptyFiles
}

/// Expected blank-path error.
fn blank_path_error() -> Failure {
    RunError::BlankPath
}

/// Expected workflow walk error.
fn workflow_walk_error() -> Failure {
    RunError::Workflow(QueryError::Walk(WalkError::Unsupported))
}

/// Expected report for `valid_request`.
fn expected_report() -> Value {
    RunReport {
        files: vec![FileFindings {
            file_index: FileIndex(0),
            hits: vec![DirectHit {
                rule: RuleOrdinal(0),
                id: NodeIdentity {
                    start: Offset::from(0_u32),
                    end: Offset::from(4_u32),
                    kind: KindBits::from(1_u16),
                },
                start: Offset::from(0_u32),
                end: Offset::from(4_u32),
            }],
        }],
        profile: RecordedProfile::Off,
    }
}

/// Run one request through the real query entry built by the SDK registry.
fn subject(request: Input) -> Result<Value, Failure> {
    let subscriber = tracing_subscriber::fmt()
        .with_writer(std::io::sink)
        .finish();
    tracing::subscriber::with_default(subscriber, || {
        let registry = ProviderRegistry::new()
            .with_provider(ProviderDescriptor {
                name: ProviderName(String::from("sample")),
            })
            .with_connections(|| -> Result<Vec<ProviderDescriptor>, Infallible> { Ok(Vec::new()) });
        let registered = match registry {
            Ok(registered) => registered,
            Err(never) => match never {},
        };
        let mut entry = registered.build_runner(SampleEngine);
        entry.run(request)
    })
}

/// Run one request through an entry backed by a failing workflow.
fn failing_subject(request: Input) -> Result<Value, Failure> {
    let mut entry = crate::factory::new(FailingQueryWorkflow);
    entry.run(request)
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
    assert!(matches!(
        subject(empty_request()),
        Err(RunError::EmptyFiles)
    ));
    assert!(matches!(
        subject(blank_path_request()),
        Err(RunError::BlankPath)
    ));
}

#[test]
fn fails() {
    cases::run(CASES, Word::Fails, failing_subject);
    assert!(matches!(
        failing_subject(valid_request()),
        Err(RunError::Workflow(_))
    ));
}
