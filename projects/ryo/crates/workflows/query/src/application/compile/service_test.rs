//! Behavioral contract proofs for `CompileService` covering Stage-1 and multi-file compilation.

use super::errors::CompileError;
use super::factory;
use super::interface::CompileServicePort;
use super::types::{
    BuiltinFilesSchemaNames, CompileAdapterId, CompileHostedColumnName, CompileHostedRelationName,
    CompileMultiPackInput, CompileMultiPlansInput, CompileProviderId, CompileRuleName,
    CompileRuleOrdinal, CompileRuleSource, CompileStageOneInput, CompileStageOnePlansInput,
    CompiledKindCount, CompiledRuleCount, ExpectedColumnSpec, ExpectedHostedSpec,
    HostedNullability, MultiRuleSourceInput, ProviderCompileMeta, StageOneRuleSource,
};
use instrumentation::Off;
use ryo_language::author::types::FixedNames;
use ryo_language::connection::concepts::vocabulary::types::{
    FieldNames, WalkKinds, WalkVocabulary,
};
use ryo_language::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, NameText, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use ryo_operators::compare::errors::CompareCompileError;
use ryo_operators::direct_match::errors::DirectCompileError;
use ryo_plan::compare_plan::types::{CompareCellType, ExtractPlan, ParameterBindings};
use ryo_ryoql::pattern::types::PatternLibrary;
use ryo_table::table::types::Count;

fn sample_meta(identity: &str, node_kinds: usize) -> ProviderCompileMeta {
    ProviderCompileMeta {
        adapter_id: CompileAdapterId(Box::from("sample")),
        provider_identity: CompileProviderId(Box::from(identity)),
        vocab: WalkVocabulary {
            node_kinds: Count(node_kinds),
            roots: Vec::new(),
            kinds: WalkKinds(vec![NameText("item")]),
            fields: FieldNames(Vec::new()),
            fixed: FixedNames(Vec::new()),
            grammar: Vec::new(),
        },
        capabilities: ProviderCapabilities {
            supported_properties: SyntaxPropertyMask::EMPTY,
            token_properties: SyntaxPropertyMask::EMPTY,
            static_name_raw_bytes: RawNameNormalization::Normalized,
            string_decoded_source: StringDecodedSource::LocalSpan,
            escape_introducers: EscapeIntroducers::Backslash,
            binding_target_source: BindingTargetSource::Verbatim,
            scoped_directives: DirectiveSupport::Unsupported,
            binding_root_axis: BindingRootSupport::Unsupported,
            multi_valued_fields: MultiValuedFields::EMPTY,
        },
        module_settings: Vec::new(),
        builtin_files: BuiltinFilesSchemaNames {
            relation_name: CompileHostedRelationName(Box::from("files")),
            path_col: CompileHostedColumnName(Box::from("path")),
            lines_col: CompileHostedColumnName(Box::from("lines")),
            bytes_col: CompileHostedColumnName(Box::from("bytes")),
        },
    }
}

fn build_service(identity: &str, node_kinds: usize) -> impl CompileServicePort {
    let tokens_a = ryo_ryoql::query_tokens::factory::new(Off);
    let parser_a = ryo_ryoql::factory::new(tokens_a, PatternLibrary::empty(), Off);
    let pat_inner = ryo_plan::pattern_plan::concepts::pattern_lowerer::factory::new(Off);
    let pat_lower = ryo_plan::pattern_lower::factory::new(pat_inner, Off);
    let pattern_plan = ryo_plan::factory::new(parser_a, pat_lower, Off);

    let tokens_b = ryo_ryoql::query_tokens::factory::new(Off);
    let parser_b = ryo_ryoql::factory::new(tokens_b, PatternLibrary::empty(), Off);
    let cmp_pat_inner = ryo_plan::pattern_plan::concepts::pattern_lowerer::factory::new(Off);
    let cmp_pat_lower = ryo_plan::pattern_lower::factory::new(cmp_pat_inner, Off);
    let cmp_lower =
        ryo_plan::compare_plan::concepts::compare_lowerer::factory::new(cmp_pat_lower, Off);
    let compare_plan = ryo_plan::compare_plan::factory::new(parser_b, cmp_lower, Off);

    let compiler = ryo_operators::direct_match::concepts::compiler::factory::new(Off);
    let cmp_op_compiler = ryo_operators::direct_match::concepts::compiler::factory::new(Off);
    let cmp_op_pat_inner = ryo_plan::pattern_plan::concepts::pattern_lowerer::factory::new(Off);
    let cmp_op_pat_lower = ryo_plan::pattern_lower::factory::new(cmp_op_pat_inner, Off);
    let cmp_op_lower =
        ryo_plan::compare_plan::concepts::compare_lowerer::factory::new(cmp_op_pat_lower, Off);
    let compare_compiler =
        ryo_operators::compare::concepts::compare_compiler::factory::new(cmp_op_lower, Off);
    let compare_executor = ryo_operators::compare::concepts::compare_executor::factory::new(Off);
    let compare = ryo_operators::compare::factory::new(
        cmp_op_compiler,
        compare_compiler,
        compare_executor,
        Off,
    );
    factory::new(
        sample_meta(identity, node_kinds),
        pattern_plan,
        compare_plan,
        compiler,
        compare,
        Off,
    )
}

fn check_hosted_errors(service: &impl CompileServicePort) {
    let sample_rule = || {
        vec![MultiRuleSourceInput {
            rule_name: CompileRuleName(Box::from("m1")),
            rule_source: CompileRuleSource(Box::from("item")),
            bindings: ParameterBindings::empty(),
        }]
    };
    let make_hosted = |rel: &str, col: &str| ExpectedHostedSpec {
        relation_name: CompileHostedRelationName(Box::from(rel)),
        columns: Box::from([ExpectedColumnSpec {
            column_name: CompileHostedColumnName(Box::from(col)),
            cell_type: CompareCellType::File,
            nullability: HostedNullability::NonNull,
        }]),
    };
    assert_eq!(
        service
            .compile_multi_pack(CompileMultiPackInput {
                rules: sample_rule(),
                expected_hosted: vec![make_hosted("files", "path")],
            })
            .err(),
        Some(CompileError::ReservedRelationName)
    );
    let dup = make_hosted("imports", "path");
    assert_eq!(
        service
            .compile_multi_pack(CompileMultiPackInput {
                rules: sample_rule(),
                expected_hosted: vec![dup.clone(), dup],
            })
            .err(),
        Some(CompileError::DuplicateRelationName)
    );
    assert_eq!(
        service
            .compile_multi_pack(CompileMultiPackInput {
                rules: sample_rule(),
                expected_hosted: vec![make_hosted("imports", "   ")],
            })
            .err(),
        Some(CompileError::InvalidHostedRelation)
    );
}

fn check(service: &impl CompileServicePort) {
    let compiled = match service.compile_stage_one_plans(CompileStageOnePlansInput {
        rule_names: Vec::new(),
        settings: Vec::new(),
        plans: Vec::new(),
    }) {
        Ok(data) => data,
        Err(err) => panic!("compile_stage_one_plans failed: {err}"),
    };
    assert_eq!(compiled.rule_count, CompiledRuleCount(0_usize));
    assert_eq!(compiled.kind_count, CompiledKindCount(1_usize));
    assert_eq!(
        service
            .compile_stage_one(CompileStageOneInput {
                rules: Vec::new(),
                settings: Vec::new(),
            })
            .err(),
        Some(CompileError::EmptyRulePack)
    );
    assert_eq!(
        service
            .compile_stage_one(CompileStageOneInput {
                rules: vec![StageOneRuleSource {
                    rule_name: CompileRuleName(Box::from("r1")),
                    rule_source: CompileRuleSource(Box::from("   ")),
                }],
                settings: Vec::new(),
            })
            .err(),
        Some(CompileError::BlankRule)
    );
    assert_eq!(
        service
            .compile_stage_one(CompileStageOneInput {
                rules: vec![StageOneRuleSource {
                    rule_name: CompileRuleName(Box::from("r1")),
                    rule_source: CompileRuleSource(Box::from("not a valid ryoql pattern ((((")),
                }],
                settings: Vec::new(),
            })
            .err(),
        Some(CompileError::PatternPlanFailed)
    );
    assert_eq!(
        service
            .compile_multi_pack(CompileMultiPackInput {
                rules: Vec::new(),
                expected_hosted: Vec::new(),
            })
            .err(),
        Some(CompileError::EmptyRulePack)
    );
    assert_eq!(
        service
            .compile_multi_pack(CompileMultiPackInput {
                rules: vec![MultiRuleSourceInput {
                    rule_name: CompileRuleName(Box::from("m1")),
                    rule_source: CompileRuleSource(Box::from("not a valid multi query ((((")),
                    bindings: ParameterBindings::empty(),
                }],
                expected_hosted: Vec::new(),
            })
            .err(),
        Some(CompileError::ComparePlanFailed)
    );
    check_hosted_errors(service);
}

#[test]
fn compile_service_satisfies_contract_and_covers_error_variants() {
    let valid = build_service("sample-v1", 1_usize);
    check(&valid);

    let blank = build_service("   ", 1_usize);
    assert_eq!(
        blank
            .compile_stage_one_plans(CompileStageOnePlansInput {
                rule_names: Vec::new(),
                settings: Vec::new(),
                plans: Vec::new(),
            })
            .err(),
        Some(CompileError::EmptyProviderIdentity)
    );

    let invalid_vocab = build_service("sample-v1", 9_usize);
    assert_eq!(
        invalid_vocab
            .compile_stage_one(CompileStageOneInput {
                rules: vec![StageOneRuleSource {
                    rule_name: CompileRuleName(Box::from("r1")),
                    rule_source: CompileRuleSource(Box::from("item")),
                }],
                settings: Vec::new(),
            })
            .err(),
        Some(CompileError::InvalidVocabulary)
    );

    let conflict = CompileError::ConflictingExtractSchema;
    assert_eq!(conflict, CompileError::ConflictingExtractSchema);
    let direct_err = CompileError::from(DirectCompileError::WildcardRoot);
    assert!(matches!(direct_err, CompileError::Direct(_)));
    let compare_err = CompileError::from(CompareCompileError::EmptyBindings);
    assert!(matches!(compare_err, CompileError::Compare(_)));

    // P1-02: multi-file fingerprints must incorporate both match_rule_ordinals and compare_rule_ordinals.
    let fp_base = match valid.compile_multi_plans(CompileMultiPlansInput {
        match_plans: Vec::new(),
        match_rule_ordinals: vec![CompileRuleOrdinal(0_usize)],
        extract_plan: ExtractPlan::empty(),
        compare_plans: Vec::new(),
        compare_rule_ordinals: vec![CompileRuleOrdinal(1_usize)],
        expected_hosted: Vec::new(),
    }) {
        Ok(data) => data.fingerprint,
        Err(err) => panic!("fp_base compile failed: {err}"),
    };
    let fp_match_ord = match valid.compile_multi_plans(CompileMultiPlansInput {
        match_plans: Vec::new(),
        match_rule_ordinals: vec![CompileRuleOrdinal(7_usize)],
        extract_plan: ExtractPlan::empty(),
        compare_plans: Vec::new(),
        compare_rule_ordinals: vec![CompileRuleOrdinal(1_usize)],
        expected_hosted: Vec::new(),
    }) {
        Ok(data) => data.fingerprint,
        Err(err) => panic!("fp_match_ord compile failed: {err}"),
    };
    let fp_compare_ord = match valid.compile_multi_plans(CompileMultiPlansInput {
        match_plans: Vec::new(),
        match_rule_ordinals: vec![CompileRuleOrdinal(0_usize)],
        extract_plan: ExtractPlan::empty(),
        compare_plans: Vec::new(),
        compare_rule_ordinals: vec![CompileRuleOrdinal(9_usize)],
        expected_hosted: Vec::new(),
    }) {
        Ok(data) => data.fingerprint,
        Err(err) => panic!("fp_compare_ord compile failed: {err}"),
    };
    assert_ne!(
        fp_base, fp_match_ord,
        "match_rule_ordinals must perturb the multi-file fingerprint"
    );
    assert_ne!(
        fp_base, fp_compare_ord,
        "compare_rule_ordinals must perturb the multi-file fingerprint"
    );
    assert_ne!(
        valid.provider_contract(),
        build_service("sample-v2", 1_usize).provider_contract(),
        "provider_contract must differ when provider_identity changes"
    );
}
