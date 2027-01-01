//! Shared behavioral contract that every `QueryUseCase` implementation must pass.

use super::super::errors::QueryError;
use super::super::interface::QueryUseCase;
use super::super::types::{
    BatchBytes, BatchExecutionStats, BatchFiles, BatchPath, BatchReport as QueryReport,
    BatchRequest as QueryRequest, CacheIdentityDomain, CacheLoadOutcome, ClauseCount,
    ComparisonCompleteness, CompiledExecutionPlan, CompiledPack, FileContextMeta, FileCount,
    FileFindings, FileIndex, FileModulePath, KindCount, PackRuleCount, ProfileRecording,
    ProgramFingerprint, ProviderContractDigest, RecordedProfile, RejectedFilePolicy, SourceFile,
};
use crate::application::compile::interface::CompileServicePort as _;
use crate::application::compile::types::{
    BuiltinColumnName, BuiltinFilesSchemaNames, BuiltinRelationName, CompileLanguageName,
    CompileProviderId, ProviderCompileMeta,
};
use crate::cases::{Case, CaseName, Expect, Word};
use instrumentation::Off;
use ryo_language::Flag;
use ryo_language::author::types::FixedNames;
use ryo_language::connection::concepts::vocabulary::types::{
    FieldNames, WalkKinds, WalkVocabulary,
};
use ryo_language::{
    BindingRootSupport, BindingTargetSource, Count, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, NameText, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use ryo_operators::compare::concepts::{compare_compiler, compare_executor};
use ryo_operators::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use ryo_plan::compare_plan::concepts::compare_lowerer;
use ryo_plan::pattern_lower;
use ryo_plan::pattern_plan::concepts::pattern_lowerer;

fn empty_pack() -> CompiledPack {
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
    let meta = ProviderCompileMeta {
        language_name: CompileLanguageName(Box::from("unit-provider")),
        provider_identity: CompileProviderId(Box::from("unit-provider:v1")),
        vocab: WalkVocabulary {
            grammar: Vec::new(),
            roots: vec![NameText("item")],
            node_kinds: Count(1_usize),
            kinds: WalkKinds(vec![NameText("item")]),
            fields: FieldNames(vec![NameText("")]),
            fixed: FixedNames(Vec::new()),
        },
        capabilities: caps,
    };
    let builtin_files = BuiltinFilesSchemaNames {
        relation_name: BuiltinRelationName(Box::from("files")),
        path_col: BuiltinColumnName(Box::from("path")),
        lines_col: BuiltinColumnName(Box::from("lines")),
        bytes_col: BuiltinColumnName(Box::from("bytes")),
    };
    let compare_svc = ryo_operators::compare::factory::new(
        ryo_operators::direct_match::concepts::compiler::factory::new(Off),
        compare_compiler::factory::new(compare_lowerer::factory::new(Off), Off),
        compare_executor::factory::new(Off),
        Off,
    );
    let qb_pat = pattern_lower::factory::new(pattern_lowerer::factory::new(Off), Off);
    let qb_cmp = compare_lowerer::factory::new(Off);
    let qb_core = ryo_plan::query_builder::concepts::builder::factory::new(qb_pat, qb_cmp, Off);
    let query_builder = ryo_plan::query_builder::factory::new(qb_core, Off);
    let compile_svc = crate::application::compile::factory::new(
        vec![meta],
        builtin_files,
        query_builder,
        ryo_operators::direct_match::concepts::compiler::factory::new(Off),
        compare_svc,
        Off,
    );
    let contract_digest = ProviderContractDigest(compile_svc.provider_contract().0);
    let compiler = ryo_operators::direct_match::concepts::compiler::factory::new(Off);
    let program = match compiler.compile_with_capabilities(&[], caps, &[]) {
        Ok(prog) => prog,
        Err(err) => panic!("empty direct program compile failed: {err}"),
    };
    let profile = program.profile.clone();
    CompiledPack {
        execution: CompiledExecutionPlan::SingleFile {
            program: Box::new(program),
        },
        fingerprint: ProgramFingerprint([0_u8; 32]),
        provider_contract: contract_digest,
        domain: CacheIdentityDomain {
            rule_count: PackRuleCount(0_usize),
            kind_count: KindCount(0_usize),
        },
        profile,
        kind_names: Box::new([]),
        extract_clauses: ClauseCount(0_usize),
        compare_clauses: ClauseCount(0_usize),
    }
}

/// Shared contract cases executed against any `QueryUseCase` implementation.
pub(crate) const CASES: &[Case<QueryRequest, QueryReport, QueryError>] = &[
    Case {
        name: CaseName("non-empty batch evaluates one live file"),
        word: Word::Succeeds,
        input: || QueryRequest {
            program: empty_pack(),
            files: BatchFiles::Memory(vec![SourceFile {
                path: BatchPath(String::from("sample.txt")),
                source: BatchBytes(b"body".to_vec()),
                meta: FileContextMeta {
                    executable: Flag::Lowered,
                    readable: Flag::Raised,
                    module: FileModulePath(Box::from("")),
                },
            }]),
            additional_files: Vec::new(),
            recording: ProfileRecording::Off,
            rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
        },
        expect: Expect::Value(|| QueryReport {
            files: vec![FileFindings {
                file_index: FileIndex(0_usize),
                path: BatchPath(String::from("sample.txt")),
                hits: Vec::new(),
            }],
            rejected_files: Vec::new(),
            diagnostics: Vec::new(),
            live_file_indices: vec![FileIndex(0_usize)],
            replayed_file_indices: Vec::new(),
            unreadable_file_indices: Vec::new(),
            compare_hits: Vec::new(),
            completeness: ComparisonCompleteness::Complete,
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
            files: BatchFiles::Memory(Vec::new()),
            additional_files: Vec::new(),
            recording: ProfileRecording::Off,
            rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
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
