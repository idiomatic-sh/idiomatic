//! Schema acceptance and refusal tests for `query run`.

use super::{RunRequestSchema, RunRequestSchemaError};
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::resources::query::run::types::{
    BatchBytes, BatchPath, CompiledQuery, ProfileRecording, ProgramFingerprintDigest, RunRequest,
    SdkRuleCount, SourceFile,
};
use instrumentation::Off;
use ryo_language::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use ryo_operators::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use ryo_operators::direct_match::schema::DirectProgram;
use ryo_query::inbound::use_cases::query::types::{
    CacheIdentityDomain, CompiledPack, KindCount, PackRuleCount, ProgramFingerprint, QueryRequest,
};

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

fn empty_direct_program() -> DirectProgram {
    let compiler = ryo_operators::direct_match::concepts::compiler::factory::new(Off);
    let caps = ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::EMPTY,
        token_properties: SyntaxPropertyMask::EMPTY,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        escape_introducers: EscapeIntroducers::Backslash,
        binding_target_source: BindingTargetSource::Verbatim,
        scoped_directives: DirectiveSupport::Unsupported,
        binding_root_axis: BindingRootSupport::Unsupported,
        multi_valued_fields: MultiValuedFields::EMPTY,
    };
    match compiler.compile_with_capabilities(&[], caps, &[]) {
        Ok(program) => program,
        Err(err) => panic!("empty direct program failed: {err}"),
    }
}

/// Build an empty compiled Stage-1 query fixture.
fn empty_compiled_query() -> CompiledQuery {
    let program = empty_direct_program();
    let compiled_profile = program.profile.clone();
    CompiledQuery {
        compiled_pack: CompiledPack {
            program,
            fingerprint: ProgramFingerprint([0_u8; 32]),
            domain: CacheIdentityDomain {
                rule_count: PackRuleCount(0_usize),
                kind_count: KindCount(0_usize),
            },
            kind_names: Box::from([]),
        },
        compiled_fingerprint: ProgramFingerprintDigest([0_u8; 32]),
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
