//! Shared behavioral contract that every `QueryUseCase` implementation must pass.

use super::super::errors::QueryError;
use super::super::interface::QueryUseCase;
use super::super::types::{
    BatchBytes, BatchExecutionStats, BatchPath, CacheIdentityDomain, CacheLoadOutcome,
    CompiledPack, FileCount, FileFindings, FileIndex, KindCount, PackRuleCount, ProfileRecording,
    ProgramFingerprint, QueryReport, QueryRequest, RecordedProfile, SourceFile,
};
use crate::cases::{Case, CaseName, Expect, Word};
use instrumentation::Off;
use ryo_language::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use ryo_operators::direct_match::concepts::compiler::interface::CompilerServicePort as _;

fn empty_pack() -> CompiledPack {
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
    let program = match compiler.compile_with_capabilities(&[], caps, &[]) {
        Ok(prog) => prog,
        Err(err) => panic!("empty direct program compile failed: {err}"),
    };
    CompiledPack {
        program,
        fingerprint: ProgramFingerprint([0_u8; 32]),
        domain: CacheIdentityDomain {
            rule_count: PackRuleCount(0_usize),
            kind_count: KindCount(0_usize),
        },
        kind_names: Box::new([]),
    }
}

/// Shared contract cases executed against any `QueryUseCase` implementation.
pub(crate) const CASES: &[Case<QueryRequest, QueryReport, QueryError>] = &[
    Case {
        name: CaseName("non-empty batch evaluates one live file"),
        word: Word::Succeeds,
        input: || QueryRequest {
            program: empty_pack(),
            files: vec![SourceFile {
                path: BatchPath(String::from("sample.txt")),
                source: BatchBytes(b"body".to_vec()),
            }],
            recording: ProfileRecording::Off,
        },
        expect: Expect::Value(|| QueryReport {
            files: vec![FileFindings {
                file_index: FileIndex(0_usize),
                hits: Vec::new(),
            }],
            rejected_files: Vec::new(),
            diagnostics: Vec::new(),
            live_file_indices: vec![FileIndex(0_usize)],
            replayed_file_indices: Vec::new(),
            stats: BatchExecutionStats {
                files_executed: FileCount(1_usize),
                files_from_cache: FileCount(0_usize),
                files_rejected: FileCount(0_usize),
                files_rejected_live: FileCount(0_usize),
            },
            cache_load: CacheLoadOutcome::Disabled,
            profile: RecordedProfile::Off,
        }),
    },
    Case {
        name: CaseName("empty batch is refused"),
        word: Word::Refuses,
        input: || QueryRequest {
            program: empty_pack(),
            files: Vec::new(),
            recording: ProfileRecording::Off,
        },
        expect: Expect::Error(|| QueryError::EmptyFiles),
    },
];

/// Run one contract request through the supplied `QueryUseCase` implementation.
pub(crate) fn check(
    use_case: &impl QueryUseCase,
    request: QueryRequest,
) -> Result<QueryReport, QueryError> {
    use_case.query(request)
}
