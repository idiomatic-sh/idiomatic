//! Behavioral contract proofs for `CompileService` covering Stage-1 and multi-file compilation.

use super::errors::CompileError;
use super::factory;
use super::interface::CompileServicePort;
use super::types::{
    BuiltinFilesSchemaNames, CompileAdapterId, CompileHostedColumnName, CompileHostedRelationName,
    CompileMultiBuiltInput, CompileMultiPackInput, CompileMultiPlansInput, CompileProviderId,
    CompileRuleName, CompileRuleOrdinal, CompileRuleSource, CompileStageOneBuiltInput,
    CompileStageOneInput, CompileStageOnePlansInput, CompiledClauseCount, CompiledKindCount,
    CompiledRuleCount, ExpectedColumnSpec, ExpectedHostedSpec, HostedNullability,
    MultiBuiltRuleInput, MultiRuleSourceInput, ProviderCompileMeta, StageOneBuiltRule,
    StageOneRuleSource,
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
use ryo_plan::compare_plan::types::{CompareCellType, ComparePlan, ExtractPlan, ParameterBindings};
use ryo_plan::pattern_plan::interface::PatternPlanServicePort as _;
use ryo_plan::pattern_plan::types::MatchPlan;
use ryo_plan::query_builder::types::{
    CaptureBinding, CompareBindingSpec, CompareClauseSpec, ComparePredSpec, CompareValueExpr,
    EmitExtent, ExtractClauseSpec, ExtractColumnSpec, FactExpr, MatchQueryStage, MultiQuerySpec,
    NodeAnchor, QueryClause, QuerySpec, RuleArm, SuppressionPolicy,
};
use ryo_relations::description::types::{GrammarClosure, KindVocabulary, KindWord, LanguageName};
use ryo_relations::table::types::Count;
use ryo_ryoql::pattern::types::PatternLibrary;
use sha2::{Digest as _, Sha256};
use std::fmt::Write as _;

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
    let qb_pat = ryo_plan::pattern_lower::factory::new(
        ryo_plan::pattern_plan::concepts::pattern_lowerer::factory::new(Off),
        Off,
    );
    let qb_cmp_pat = ryo_plan::pattern_lower::factory::new(
        ryo_plan::pattern_plan::concepts::pattern_lowerer::factory::new(Off),
        Off,
    );
    let qb_cmp = ryo_plan::compare_plan::concepts::compare_lowerer::factory::new(qb_cmp_pat, Off);
    let qb_core = ryo_plan::query_builder::concepts::builder::factory::new(qb_pat, qb_cmp, Off);
    let query_builder = ryo_plan::query_builder::factory::new(qb_core, Off);
    factory::new(
        sample_meta(identity, node_kinds),
        pattern_plan,
        compare_plan,
        query_builder,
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

    // P1-02 / R8-P1-6: mismatched ordinal map lengths must fail closed at compile time.
    let one_match_plan = sample_match_plan();
    let one_compare_plan = ComparePlan {
        clauses: Vec::new(),
    };
    assert_eq!(
        valid
            .compile_multi_plans(CompileMultiPlansInput {
                match_plans: Vec::new(),
                match_rule_ordinals: vec![CompileRuleOrdinal(0_usize)],
                extract_plan: ExtractPlan::empty(),
                compare_plans: Vec::new(),
                compare_rule_ordinals: Vec::new(),
                expected_hosted: Vec::new(),
            })
            .err(),
        Some(CompileError::RuleOrdinalMismatch),
        "excess match_rule_ordinals must be rejected at compile time"
    );
    assert_eq!(
        valid
            .compile_multi_plans(CompileMultiPlansInput {
                match_plans: vec![one_match_plan.clone()],
                match_rule_ordinals: Vec::new(),
                extract_plan: ExtractPlan::empty(),
                compare_plans: Vec::new(),
                compare_rule_ordinals: Vec::new(),
                expected_hosted: Vec::new(),
            })
            .err(),
        Some(CompileError::RuleOrdinalMismatch),
        "missing match_rule_ordinals must be rejected at compile time"
    );
    assert_eq!(
        valid
            .compile_multi_plans(CompileMultiPlansInput {
                match_plans: Vec::new(),
                match_rule_ordinals: Vec::new(),
                extract_plan: ExtractPlan::empty(),
                compare_plans: Vec::new(),
                compare_rule_ordinals: vec![CompileRuleOrdinal(1_usize)],
                expected_hosted: Vec::new(),
            })
            .err(),
        Some(CompileError::RuleOrdinalMismatch),
        "excess compare_rule_ordinals must be rejected at compile time"
    );
    assert_eq!(
        valid
            .compile_multi_plans(CompileMultiPlansInput {
                match_plans: Vec::new(),
                match_rule_ordinals: Vec::new(),
                extract_plan: ExtractPlan::empty(),
                compare_plans: vec![one_compare_plan.clone()],
                compare_rule_ordinals: Vec::new(),
                expected_hosted: Vec::new(),
            })
            .err(),
        Some(CompileError::RuleOrdinalMismatch),
        "missing compare_rule_ordinals must be rejected at compile time"
    );

    // Multi-file fingerprints must incorporate both match_rule_ordinals and compare_rule_ordinals.
    let fp_base = match valid.compile_multi_plans(CompileMultiPlansInput {
        match_plans: vec![one_match_plan.clone()],
        match_rule_ordinals: vec![CompileRuleOrdinal(0_usize)],
        extract_plan: ExtractPlan::empty(),
        compare_plans: vec![one_compare_plan.clone()],
        compare_rule_ordinals: vec![CompileRuleOrdinal(1_usize)],
        expected_hosted: Vec::new(),
    }) {
        Ok(data) => data.fingerprint,
        Err(err) => panic!("fp_base compile failed: {err}"),
    };
    let fp_match_ord = match valid.compile_multi_plans(CompileMultiPlansInput {
        match_plans: vec![one_match_plan.clone()],
        match_rule_ordinals: vec![CompileRuleOrdinal(7_usize)],
        extract_plan: ExtractPlan::empty(),
        compare_plans: vec![one_compare_plan.clone()],
        compare_rule_ordinals: vec![CompileRuleOrdinal(1_usize)],
        expected_hosted: Vec::new(),
    }) {
        Ok(data) => data.fingerprint,
        Err(err) => panic!("fp_match_ord compile failed: {err}"),
    };
    let fp_compare_ord = match valid.compile_multi_plans(CompileMultiPlansInput {
        match_plans: vec![one_match_plan],
        match_rule_ordinals: vec![CompileRuleOrdinal(0_usize)],
        extract_plan: ExtractPlan::empty(),
        compare_plans: vec![one_compare_plan],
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

fn sample_match_plan() -> MatchPlan {
    let tokens = ryo_ryoql::query_tokens::factory::new(Off);
    let parser = ryo_ryoql::factory::new(tokens, PatternLibrary::empty(), Off);
    let pat_inner = ryo_plan::pattern_plan::concepts::pattern_lowerer::factory::new(Off);
    let pat_lower = ryo_plan::pattern_lower::factory::new(pat_inner, Off);
    let planner = ryo_plan::factory::new(parser, pat_lower, Off);
    let vocab = KindVocabulary {
        grammar: Vec::new(),
        roots: Vec::new(),
        language: LanguageName::from(String::from("sample")),
        kinds: vec![KindWord::from(String::from("item"))],
        fields: Vec::new(),
        fixed: Vec::new(),
    };
    match planner.lower_with_capabilities(
        "match x: item; emit x;".into(),
        &vocab,
        Count(1_usize),
        sample_meta("sample-v1", 1_usize).capabilities,
    ) {
        Ok(plan) => plan,
        Err(err) => panic!("sample_match_plan lowering failed: {err:?}"),
    }
}

fn hex_digest(bytes: [u8; 32]) -> String {
    let mut out = String::with_capacity(64_usize);
    for b in bytes {
        assert_eq!(write!(&mut out, "{b:02x}"), Ok(()));
    }
    out
}

fn push_golden_provider_meta(h: &mut Sha256) {
    let push_bytes = |h: &mut Sha256, bytes: &[u8]| {
        h.update(u64::try_from(bytes.len()).unwrap_or(u64::MAX).to_le_bytes());
        h.update(bytes);
    };
    let push_u64 = |h: &mut Sha256, val: u64| {
        h.update(val.to_le_bytes());
    };
    push_bytes(h, b"sample");
    push_bytes(h, b"golden-provider:v1");
    push_u64(h, 1_u64); // node_kinds
    push_u64(h, 0_u64); // roots.len
    push_u64(h, 1_u64); // kinds.len
    push_bytes(h, b"item");
    push_u64(h, 0_u64); // fields.len
    push_u64(h, 0_u64); // fixed.len
    push_u64(h, 1_u64); // grammar.len
    h.update(0x0102_u16.to_le_bytes()); // root
    push_u64(h, 2_u64); // children.len
    h.update(0x0304_u16.to_le_bytes());
    h.update(0x0506_u16.to_le_bytes());
    push_u64(h, 3_u64); // descendants.len
    h.update(0x0708_u16.to_le_bytes());
    h.update(0x090A_u16.to_le_bytes());
    h.update(0x0B0C_u16.to_le_bytes());
    // ProviderCapabilities in explicit canonical little-endian order:
    push_u64(h, 0_u64); // supported_properties
    push_u64(h, 0_u64); // token_properties
    h.update([0_u8]); // static_name_raw_bytes = Normalized
    h.update([0_u8]); // string_decoded_source = LocalSpan
    push_u64(h, 8_u64); // multi_valued_fields.words length prefix
    for _ in 0_usize..8_usize {
        push_u64(h, 0_u64); // multi_valued_fields.words[0..8]
    }
    h.update([3_u8]); // escape_introducers = Backslash
    h.update([0_u8]); // binding_target_source = Verbatim
    h.update([0_u8]); // scoped_directives = Unsupported
    h.update([0_u8]); // binding_root_axis = Unsupported
}

fn push_golden_sample_match_plan(h: &mut Sha256) {
    h.update(0x4E4C_504D_u32.to_le_bytes()); // MPLN
    h.update([0_u8]); // MatchElement::Node
    h.update(1_u64.to_le_bytes()); // kinds.len = 1
    h.update(0_u16.to_le_bytes()); // KindBits(0)
    h.update([0_u8]); // LineSpatialFilter::Any
    h.update(0_u64.to_le_bytes()); // tests.len
    h.update(0_u64.to_le_bytes()); // edges.len
    h.update([0_u8]); // CaptureMode::Project
    h.update([3_u8]); // MatchExtent::Single
    h.update(0_u64.to_le_bytes()); // conditions.len
    h.update(0_u64.to_le_bytes()); // or_groups.len
    h.update([0_u8]); // EmissionPolicy::Unconditional
    h.update(0_u64.to_le_bytes()); // alternatives.len
}

fn expected_golden_contract_digest() -> [u8; 32] {
    let mut h = Sha256::new();
    let domain = b"ryo.provider.contract.v1";
    h.update(
        u64::try_from(domain.len())
            .unwrap_or(u64::MAX)
            .to_le_bytes(),
    );
    h.update(domain);
    push_golden_provider_meta(&mut h);
    h.finalize().into()
}

fn expected_golden_stage1_digest() -> [u8; 32] {
    let mut h = Sha256::new();
    let domain = b"ryo.stage1.fp.v3";
    h.update(
        u64::try_from(domain.len())
            .unwrap_or(u64::MAX)
            .to_le_bytes(),
    );
    h.update(domain);
    push_golden_provider_meta(&mut h);
    h.update(1_u64.to_le_bytes()); // rule_count
    h.update(1_u64.to_le_bytes()); // clause_count
    h.update(1_u64.to_le_bytes()); // rule_names.len
    h.update(2_u64.to_le_bytes()); // "r0".len
    h.update(b"r0");
    h.update(0_u64.to_le_bytes()); // settings.len
    h.update(1_u64.to_le_bytes()); // plans.len
    push_golden_sample_match_plan(&mut h);
    h.finalize().into()
}

fn expected_golden_multi_digest() -> [u8; 32] {
    let mut h = Sha256::new();
    let domain = b"ryo.multi.fp.v2";
    h.update(
        u64::try_from(domain.len())
            .unwrap_or(u64::MAX)
            .to_le_bytes(),
    );
    h.update(domain);
    push_golden_provider_meta(&mut h);
    h.update(1_u64.to_le_bytes()); // rule_count
    h.update(1_u64.to_le_bytes()); // clause_count
    h.update(1_u64.to_le_bytes()); // match_plans.len
    push_golden_sample_match_plan(&mut h);
    h.update(1_u64.to_le_bytes()); // match_rule_ordinals.len
    h.update(0_u64.to_le_bytes()); // ordinal 0
    h.update(0x4E4C_5045_u32.to_le_bytes()); // EPLN
    h.update(0_u64.to_le_bytes()); // extract clauses.len
    h.update(0_u64.to_le_bytes()); // extract schemas.len
    h.update(1_u64.to_le_bytes()); // compare_plans.len
    h.update(0x4E4C_5043_u32.to_le_bytes()); // CPLN
    h.update(0_u64.to_le_bytes()); // compare clauses.len
    h.update(1_u64.to_le_bytes()); // compare_rule_ordinals.len
    h.update(1_u64.to_le_bytes()); // ordinal 1
    h.update(0_u64.to_le_bytes()); // expected_hosted.len
    h.finalize().into()
}

#[test]
fn golden_canonical_little_endian_digests_pin_framing_and_grammar_closures() {
    let mut meta = sample_meta("golden-provider:v1", 1_usize);
    meta.vocab.grammar = vec![GrammarClosure {
        root: 0x0102_u16,
        children: vec![0x0304_u16, 0x0506_u16],
        descendants: vec![0x0708_u16, 0x090A_u16, 0x0B0C_u16],
    }];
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
    let qb_pat = ryo_plan::pattern_lower::factory::new(
        ryo_plan::pattern_plan::concepts::pattern_lowerer::factory::new(Off),
        Off,
    );
    let qb_cmp_pat = ryo_plan::pattern_lower::factory::new(
        ryo_plan::pattern_plan::concepts::pattern_lowerer::factory::new(Off),
        Off,
    );
    let qb_cmp = ryo_plan::compare_plan::concepts::compare_lowerer::factory::new(qb_cmp_pat, Off);
    let qb_core = ryo_plan::query_builder::concepts::builder::factory::new(qb_pat, qb_cmp, Off);
    let query_builder = ryo_plan::query_builder::factory::new(qb_core, Off);
    let service = factory::new(
        meta,
        pattern_plan,
        compare_plan,
        query_builder,
        compiler,
        compare,
        Off,
    );

    let contract_hex = hex_digest(service.provider_contract().0);
    let expected_contract_hex = hex_digest(expected_golden_contract_digest());
    assert_eq!(
        contract_hex, expected_contract_hex,
        "provider_contract must match independent canonical little-endian SHA-256 framing"
    );
    let stage1 = match service.compile_stage_one(CompileStageOneInput {
        rules: vec![StageOneRuleSource {
            rule_name: CompileRuleName(Box::from("r0")),
            rule_source: CompileRuleSource(Box::from("match x: item; emit x;")),
        }],
        settings: Vec::new(),
    }) {
        Ok(data) => hex_digest(data.fingerprint.0),
        Err(err) => panic!("golden stage1 compile failed: {err}"),
    };
    let multi = match service.compile_multi_plans(CompileMultiPlansInput {
        match_plans: vec![sample_match_plan()],
        match_rule_ordinals: vec![CompileRuleOrdinal(0_usize)],
        extract_plan: ExtractPlan::empty(),
        compare_plans: vec![ComparePlan {
            clauses: Vec::new(),
        }],
        compare_rule_ordinals: vec![CompileRuleOrdinal(1_usize)],
        expected_hosted: Vec::new(),
    }) {
        Ok(data) => hex_digest(data.fingerprint.0),
        Err(err) => panic!("golden multi compile failed: {err}"),
    };
    assert_eq!(
        stage1,
        hex_digest(expected_golden_stage1_digest()),
        "stage1 fingerprint must match independent canonical little-endian SHA-256 framing"
    );
    assert_eq!(
        multi,
        hex_digest(expected_golden_multi_digest()),
        "multi fingerprint must match independent canonical little-endian SHA-256 framing"
    );
    assert_eq!(
        contract_hex, "647eac0bc11687dc8f9bc8d61ec2a9475e363a24c343e3fdd716d113bec0f525",
        "golden provider_contract SHA-256 hex digest drifted"
    );
    assert_eq!(
        stage1, "cfb9feab25a3193ac619db9ba366d2c6b71c23b7a4faaca06fc8c6969ad99125",
        "golden Stage-1 pack SHA-256 hex digest drifted"
    );
    assert_eq!(
        multi, "83163db5e9320c5db9e448b8cae1a130e604409bf8656b705735503d7e579ab0",
        "golden 2-stage multi-file pack SHA-256 hex digest drifted"
    );

    let mut item_root = NodeAnchor::kind("item");
    item_root.node_bind = CaptureBinding::Named("x".into());
    let built_stage1 = match service.compile_stage_one_built(CompileStageOneBuiltInput {
        rules: vec![StageOneBuiltRule {
            rule_name: CompileRuleName(Box::from("r0")),
            spec: QuerySpec::of(RuleArm::Emit {
                clause: QueryClause::matching(item_root.clone()),
                primary: "x".into(),
                extent: EmitExtent::Primary,
                suppression: SuppressionPolicy::None,
            }),
        }],
        settings: Vec::new(),
    }) {
        Ok(data) => hex_digest(data.fingerprint.0),
        Err(err) => panic!("built stage1 compile failed: {err}"),
    };
    assert_eq!(
        built_stage1, stage1,
        "built QuerySpec must produce an identical Stage-1 fingerprint to equivalent RyoQL"
    );
    assert_eq!(
        service
            .compile_stage_one_built(CompileStageOneBuiltInput {
                rules: Vec::new(),
                settings: Vec::new(),
            })
            .err(),
        Some(CompileError::EmptyRulePack)
    );
    let built_multi = match service.compile_multi_built(CompileMultiBuiltInput {
        rules: vec![MultiBuiltRuleInput {
            rule_name: CompileRuleName(Box::from("m0")),
            spec: MultiQuerySpec {
                match_query: MatchQueryStage::Absent,
                extracts: vec![ExtractClauseSpec {
                    clause: QueryClause::matching(item_root),
                    relation: "items".into(),
                    columns: vec![
                        ExtractColumnSpec::scalar("name", FactExpr::text_of("x")),
                        ExtractColumnSpec::span("loc", "x"),
                    ],
                    suppression: SuppressionPolicy::None,
                }],
                compares: vec![CompareClauseSpec::clause(
                    vec![
                        CompareBindingSpec::bind("a", "items"),
                        CompareBindingSpec::bind("b", "items"),
                    ],
                    ComparePredSpec::eq(
                        CompareValueExpr::col("a", "name"),
                        CompareValueExpr::col("b", "name"),
                    ),
                    "a",
                    "loc",
                )],
            },
        }],
        expected_hosted: Vec::new(),
    }) {
        Ok(data) => data,
        Err(err) => panic!("built multi-stage query compile failed: {err}"),
    };
    assert_eq!(
        built_multi.extract_clause_count,
        CompiledClauseCount(1_usize)
    );
    assert_eq!(
        built_multi.compare_clause_count,
        CompiledClauseCount(1_usize)
    );
}
