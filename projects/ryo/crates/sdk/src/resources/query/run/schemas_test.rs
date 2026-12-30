//! Schema acceptance and refusal tests for `query run`.

use super::{RunRequestSchema, RunRequestSchemaError};
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::resources::query::run::types::{
    BatchBytes, BatchPath, CompiledQuery, ProfileRecording, ProgramFingerprintDigest, RunRequest,
    SdkRuleCount, SourceFile,
};
use ryo_engine::inbound::use_cases::query::types::QueryRequest;

/// Wire input type tested by `CASES`.
type Input = RunRequest;
/// Validated file count returned from `RunRequestSchema`.
type Value = usize;
/// Refusal error produced by `RunRequestSchema`.
type Failure = RunRequestSchemaError;

/// Schema test rows for `RunRequestSchema`.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("accepts_non_empty_batch_with_paths"),
        word: Word::Succeeds,
        input: valid_request,
        expect: Expect::Value(expected_file_count),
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

/// Build an empty compiled Stage-1 query fixture.
fn empty_compiled_query() -> CompiledQuery {
    let pack = super::super::entry_test::compile_empty_pack();
    let compiled_fingerprint = ProgramFingerprintDigest(pack.fingerprint().0);
    let compiled_profile = pack.program().profile.clone();
    CompiledQuery {
        compiled_pack: pack,
        compiled_fingerprint,
        compiled_rule_count: SdkRuleCount(0_usize),
        compiled_kind_names: Vec::new(),
        compiled_profile,
    }
}

/// Valid batch request input.
fn valid_request() -> Input {
    RunRequest {
        program: empty_compiled_query(),
        files: vec![SourceFile {
            path: BatchPath(String::from("sample.txt")),
            source: BatchBytes(b"body".to_vec()),
        }],
        recording: ProfileRecording::Off,
    }
}

/// Expected validated file count.
fn expected_file_count() -> Value {
    1_usize
}

/// Empty batch request input.
fn empty_request() -> Input {
    RunRequest {
        program: empty_compiled_query(),
        files: Vec::new(),
        recording: ProfileRecording::Off,
    }
}

/// Batch request containing a blank file path.
fn blank_path_request() -> Input {
    RunRequest {
        program: empty_compiled_query(),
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
    let query = QueryRequest::try_from(RunRequestSchema { request })?;
    Ok(query.files.len())
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
}
