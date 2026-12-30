//! Shared behavioral contract that every `QueryUseCase` implementation must pass.

use super::super::errors::QueryError;
use super::super::interface::QueryUseCase;
use super::super::types::{
    BatchBytes, BatchExecutionStats, BatchPath, CacheIdentityDomain, CacheLoadOutcome,
    CompiledPack, FileCount, FileFindings, FileIndex, KindCount, PackRuleCount, ProfileRecording,
    ProgramFingerprint, ProviderContractDigest, QueryReport, QueryRequest, RecordedProfile,
    SourceFile,
};
use crate::application::compile::interface::CompileServicePort as _;
use crate::application::compile::types::{
    BuiltinFilesSchemaNames, CompileAdapterId, CompileHostedColumnName, CompileHostedRelationName,
    CompileProviderId, ProviderCompileMeta,
};
use crate::cases::{Case, CaseName, Expect, Word};
use instrumentation::Off;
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
use ryo_ryoql::pattern::types::PatternLibrary;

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
        adapter_id: CompileAdapterId(Box::from("unit")),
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
        module_settings: Vec::new(),
        builtin_files: BuiltinFilesSchemaNames {
            relation_name: CompileHostedRelationName(Box::from("files")),
            path_col: CompileHostedColumnName(Box::from("path")),
            lines_col: CompileHostedColumnName(Box::from("lines")),
            bytes_col: CompileHostedColumnName(Box::from("bytes")),
        },
    };
    let pat_parser = ryo_ryoql::factory::new(
        ryo_ryoql::query_tokens::factory::new(Off),
        PatternLibrary::empty(),
        Off,
    );
    let pat_lower = pattern_lower::factory::new(pattern_lowerer::factory::new(Off), Off);
    let pattern_planner = ryo_plan::factory::new(pat_parser, pat_lower, Off);
    let cmp_parser = ryo_ryoql::factory::new(
        ryo_ryoql::query_tokens::factory::new(Off),
        PatternLibrary::empty(),
        Off,
    );
    let cmp_pat_lower = pattern_lower::factory::new(pattern_lowerer::factory::new(Off), Off);
    let compare_planner = ryo_plan::compare_plan::factory::new(
        cmp_parser,
        compare_lowerer::factory::new(cmp_pat_lower, Off),
        Off,
    );
    let compare_svc = ryo_operators::compare::factory::new(
        ryo_operators::direct_match::concepts::compiler::factory::new(Off),
        compare_compiler::factory::new(
            compare_lowerer::factory::new(
                pattern_lower::factory::new(pattern_lowerer::factory::new(Off), Off),
                Off,
            ),
            Off,
        ),
        compare_executor::factory::new(Off),
        Off,
    );
    let qb_pat = pattern_lower::factory::new(pattern_lowerer::factory::new(Off), Off);
    let qb_cmp = compare_lowerer::factory::new(
        pattern_lower::factory::new(pattern_lowerer::factory::new(Off), Off),
        Off,
    );
    let qb_core = ryo_plan::query_builder::concepts::builder::factory::new(qb_pat, qb_cmp, Off);
    let query_builder = ryo_plan::query_builder::factory::new(qb_core, Off);
    let compile_svc = crate::application::compile::factory::new(
        meta,
        pattern_planner,
        compare_planner,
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
    CompiledPack {
        program,
        fingerprint: ProgramFingerprint([0_u8; 32]),
        provider_contract: contract_digest,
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
