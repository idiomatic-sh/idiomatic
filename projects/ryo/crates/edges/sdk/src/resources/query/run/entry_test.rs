//! Behavioral unit tests for the `query run` SDK entry with sealed providers and instrumentation.

use super::compile::CompiledQuery;
use super::errors::RunError;
use super::interface::RunEntryServicePort as _;
use super::test_provider::DemoProvider;
use super::types::{
    BatchBytes, BatchPath, BatchStats, BoundProvider, ByteOffset, FileFindings, FileIndex,
    HitIdentity, MatchHit, NodeKindCode, ProfileRecording, ProviderDescriptor, ProviderName,
    ProviderRegistry, QueryPackSpec, RecordedProfile, RuleIndex, RuleSource, RunConfig, RunReport,
    RunRequest, SourceFile,
};
use crate::cases::{self, Case, CaseName, Expect, Word};
use core::convert::Infallible;
use instrumentation::recording::Recorder;
use ryo_language::connection::errors::WalkError;
use ryo_query::inbound::use_cases::query::errors::QueryError;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::inbound::use_cases::query::types::{QueryReport, QueryRequest};
use std::thread;

/// Input request tested by `CASES`.
type Input = RunRequest;
/// Success report produced by `RunEntryServicePort`.
type Value = RunReport;
/// Failure returned by `RunEntryServicePort`.
type Failure = RunError;

/// Workflow double that always fails with a walk error (internal composition test only).
struct FailingQueryWorkflow;

impl QueryUseCase for FailingQueryWorkflow {
    fn query(&mut self, request: QueryRequest) -> Result<QueryReport, QueryError> {
        let file_count = request.files.len();
        if file_count == 0_usize {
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
            path: BatchPath(String::from("sample.demo")),
            source: BatchBytes(b"fn foo { 1 }".to_vec()),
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
            source: BatchBytes(b"fn foo { 1 }".to_vec()),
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
    RunError::Walk(WalkError::Unsupported.to_string())
}

/// Expected report for `valid_request` (`fn foo { 1 }` -> `ident` `foo` at bytes `3..6`, kind `2`).
fn expected_report() -> Value {
    RunReport {
        files: vec![FileFindings {
            file_index: FileIndex(0_usize),
            hits: vec![MatchHit {
                rule: RuleIndex(0_usize),
                id: HitIdentity {
                    start: ByteOffset(3_u32),
                    end: ByteOffset(6_u32),
                    kind: NodeKindCode(2_u16),
                },
                start: ByteOffset(3_u32),
                end: ByteOffset(6_u32),
            }],
        }],
        rejected_files: Vec::new(),
        diagnostics: Vec::new(),
        stats: BatchStats {
            files_executed: 1_usize,
            files_from_cache: 0_usize,
            files_rejected: 0_usize,
        },
        profile: RecordedProfile::Off,
    }
}

/// Run one request through the real query entry built by the SDK registry from a sealed [`CompiledQuery`].
fn subject(request: Input) -> Result<Value, Failure> {
    let subscriber = tracing_subscriber::fmt()
        .with_writer(std::io::sink)
        .finish();
    tracing::subscriber::with_default(subscriber, || {
        let provider = BoundProvider::new(
            ProviderName(String::from("sample")),
            DemoProvider::default(),
        )?;
        let spec = QueryPackSpec {
            rules: vec![RuleSource {
                name: String::from("find_ident"),
                source: String::from("match nm: ident; emit nm;"),
            }],
            settings: Vec::new(),
        };
        let compiled = CompiledQuery::compile(provider, &spec)?;
        let registry = ProviderRegistry::empty()
            .with_provider(compiled.provider_descriptor())
            .with_connections(|| -> Result<Vec<ProviderDescriptor>, Infallible> { Ok(Vec::new()) });
        let registered = match registry {
            Ok(registered) => registered,
            Err(never) => match never {},
        };
        let mut entry = registered.build_runner(compiled, RunConfig::single_worker());
        entry.run(request)
    })
}

/// Run one request through an internal composition entry backed by a failing workflow.
fn failing_subject(request: Input) -> Result<Value, Failure> {
    let mut entry = super::composition::build(FailingQueryWorkflow);
    entry.run(request)
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
    assert!(
        matches!(subject(empty_request()), Err(RunError::EmptyFiles)),
        "empty batch must return RunError::EmptyFiles"
    );
    assert!(
        matches!(subject(blank_path_request()), Err(RunError::BlankPath)),
        "blank path must return RunError::BlankPath"
    );
}

#[test]
fn fails() {
    cases::run(CASES, Word::Fails, failing_subject);
    assert!(
        matches!(failing_subject(valid_request()), Err(RunError::Walk(_))),
        "failing workflow must return SDK-owned RunError::Walk"
    );
}

#[test]
fn caller_selected_instrumentation_records_sdk_execution_points() {
    let recorder = Recorder::default();
    let provider = BoundProvider::new(
        ProviderName(String::from("measured")),
        DemoProvider::default(),
    )
    .expect("valid provider");
    let spec = QueryPackSpec {
        rules: vec![RuleSource {
            name: String::from("r0"),
            source: String::from("match nm: ident; emit nm;"),
        }],
        settings: Vec::new(),
    };
    let compiled = CompiledQuery::compile_with_instruments(provider, &spec, recorder.clone())
        .expect("compile with recorder");
    let mut entry = crate::factory::new(
        compiled,
        RunConfig::single_worker().with_instruments(recorder.clone()),
    );
    let report = entry.run(valid_request()).expect("run succeeds");
    assert_eq!(report.files.len(), 1_usize);

    let snapshot = recorder.snapshot().expect("snapshot recorded points");
    let points = &snapshot.threads[&thread::current().id()].points;
    assert!(
        points.contains_key("query.run"),
        "caller-selected Recorder must observe query.run through SDK boundary"
    );
    assert!(
        points.contains_key("engine.execute_and_extract"),
        "caller-selected Recorder must observe engine.execute_and_extract through SDK boundary"
    );
}
