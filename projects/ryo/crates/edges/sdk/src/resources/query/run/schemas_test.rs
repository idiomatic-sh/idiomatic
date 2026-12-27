//! Schema acceptance and refusal tests for `query run`.

use super::{RunRequestSchema, RunRequestSchemaError};
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::resources::query::run::types::{
    BatchBytes, BatchPath, ProfileRecording, RunRequest, SourceFile,
};
use ryo_query::inbound::use_cases::query::types::{
    BatchBytes as CoreBatchBytes, BatchPath as CoreBatchPath,
    ProfileRecording as CoreProfileRecording, QueryRequest, SourceFile as CoreSourceFile,
};

/// Wire input type tested by `CASES`.
type Input = RunRequest;
/// Validated core output type produced by `RunRequestSchema`.
type Value = QueryRequest;
/// Refusal error produced by `RunRequestSchema`.
type Failure = RunRequestSchemaError;

/// Schema test rows for `RunRequestSchema`.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("accepts_non_empty_batch_with_paths"),
        word: Word::Succeeds,
        input: valid_request,
        expect: Expect::Value(expected_query_request),
    },
    Case {
        name: CaseName("refuses_empty_batch"),
        word: Word::Refuses,
        input: empty_request,
        expect: Expect::Error(empty_error),
    },
    Case {
        name: CaseName("refuses_blank_file_path"),
        word: Word::Refuses,
        input: blank_path_request,
        expect: Expect::Error(blank_path_error),
    },
];

/// Valid batch request input.
fn valid_request() -> Input {
    RunRequest {
        files: vec![SourceFile {
            path: BatchPath(String::from("sample.txt")),
            source: BatchBytes(b"body".to_vec()),
        }],
        recording: ProfileRecording::Off,
    }
}

/// Expected validated `QueryRequest`.
fn expected_query_request() -> Value {
    QueryRequest {
        files: vec![CoreSourceFile {
            path: CoreBatchPath(String::from("sample.txt")),
            source: CoreBatchBytes(b"body".to_vec()),
        }],
        recording: CoreProfileRecording::Off,
    }
}

/// Empty batch request input.
fn empty_request() -> Input {
    RunRequest {
        files: Vec::new(),
        recording: ProfileRecording::Off,
    }
}

/// Batch request containing a blank file path.
fn blank_path_request() -> Input {
    RunRequest {
        files: vec![SourceFile {
            path: BatchPath(String::from("   ")),
            source: BatchBytes(b"body".to_vec()),
        }],
        recording: ProfileRecording::Off,
    }
}

/// Expected empty-batch refusal error.
fn empty_error() -> Failure {
    RunRequestSchemaError::EmptyFiles
}

/// Expected blank-path refusal error.
fn blank_path_error() -> Failure {
    RunRequestSchemaError::BlankPath
}

/// Convert one wire batch request through `RunRequestSchema`.
fn subject(request: Input) -> Result<Value, Failure> {
    QueryRequest::try_from(RunRequestSchema { request })
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
    assert!(
        matches!(
            subject(empty_request()),
            Err(RunRequestSchemaError::EmptyFiles)
        ),
        "empty batch must be refused"
    );
    assert!(
        matches!(
            subject(blank_path_request()),
            Err(RunRequestSchemaError::BlankPath)
        ),
        "blank path must be refused"
    );
}
