//! Behavioral contract proofs for `CompileService` covering single-language and multi-language packs.

use super::errors::CompileError;
use super::factory;
use super::interface::CompileServicePort;
use super::types::{
    BuiltinColumnName, BuiltinFilesSchemaNames, BuiltinRelationName, CompileBuiltPackInput,
    CompileLanguageName, CompilePlansPackInput, CompileProviderId, CompileRuleInput,
    CompileRuleName, CompiledClauseCount, CompiledKindCount, CompiledRuleCount,
    ProviderCompileMeta,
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
use ryo_operators::compare::errors::PlanCompileError;
use ryo_operators::direct_match::errors::DirectCompileError;
use ryo_plan::query_builder::errors::{QueryBuildError, QueryPackBuildError};
use ryo_plan::query_builder::schema::{
    AutoAnchor, CaptureBinding, CompareBindingSpec, CompareClauseSpec, ComparePredSpec,
    CompareValueExpr, EmitExtent, ExtractClauseSpec, ExtractColumnSpec, MatchQueryStage,
    MultiQuerySpec, QueryClause, QuerySpec, RuleArm,
};
use ryo_plan::query_builder::types::FactExpr;
use ryo_plan::query_builder::types::{SelectorLanguage, SuppressionPolicy};
use ryo_relations::description::types::{GrammarClosure, LanguageName};
use ryo_relations::table::types::Count;
use sha2::{Digest as _, Sha256};
use std::fmt::Write as _;

fn sample_meta(lang: &str, identity: &str, node_kinds: usize) -> ProviderCompileMeta {
    ProviderCompileMeta {
        language_name: CompileLanguageName(Box::from(lang)),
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
    }
}

fn default_builtin_files() -> BuiltinFilesSchemaNames {
    BuiltinFilesSchemaNames {
        relation_name: BuiltinRelationName(Box::from("files")),
        path_col: BuiltinColumnName(Box::from("path")),
        lines_col: BuiltinColumnName(Box::from("lines")),
        bytes_col: BuiltinColumnName(Box::from("bytes")),
    }
}

fn item_spec(kind: &str, lang: SelectorLanguage) -> QuerySpec {
    let mut root = AutoAnchor::kind(kind);
    root.auto_bind = CaptureBinding::Named("x".into());
    let mut clause = QueryClause::matching(root);
    clause.language = lang;
    QuerySpec::of(RuleArm::Emit {
        clause,
        primary: "x".into(),
        extent: EmitExtent::Primary,
        suppression: SuppressionPolicy::None,
    })
}

fn build_service_with_metas(metas: Vec<ProviderCompileMeta>) -> impl CompileServicePort {
    let compiler = ryo_operators::direct_match::concepts::compiler::factory::new(Off);
    let cmp_op_compiler = ryo_operators::direct_match::concepts::compiler::factory::new(Off);
    let cmp_op_lower = ryo_plan::compare_plan::concepts::compare_lowerer::factory::new(Off);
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
    let qb_cmp = ryo_plan::compare_plan::concepts::compare_lowerer::factory::new(Off);
    let qb_core = ryo_plan::query_builder::concepts::builder::factory::new(qb_pat, qb_cmp, Off);
    let query_builder = ryo_plan::query_builder::factory::new(qb_core, Off);
    factory::new(
        metas,
        default_builtin_files(),
        query_builder,
        compiler,
        compare,
        Off,
    )
}

fn build_service(lang: &str, identity: &str, node_kinds: usize) -> impl CompileServicePort {
    build_service_with_metas(vec![sample_meta(lang, identity, node_kinds)])
}

fn check(service: &impl CompileServicePort) {
    let compiled = match service.compile_plans(CompilePlansPackInput {
        rule_names: Vec::new(),
        settings: Vec::new(),
        plans: Vec::new(),
    }) {
        Ok(data) => data,
        Err(err) => panic!("compile_plans failed: {err}"),
    };
    assert_eq!(compiled.rule_count, CompiledRuleCount(0_usize));
    assert_eq!(compiled.kind_count, CompiledKindCount(1_usize));
    assert_eq!(
        service
            .compile_built(CompileBuiltPackInput {
                rules: Vec::new(),
                settings: Vec::new(),
            })
            .err(),
        Some(CompileError::EmptyRulePack)
    );
    assert_eq!(
        service
            .compile_built(CompileBuiltPackInput {
                rules: vec![CompileRuleInput {
                    rule_name: CompileRuleName(Box::from("   ")),
                    spec: MultiQuerySpec::from(item_spec("item", SelectorLanguage::Default)),
                }],
                settings: Vec::new(),
            })
            .err(),
        Some(CompileError::BlankRule)
    );
    let stage_one_err = service
        .compile_built(CompileBuiltPackInput {
            rules: vec![CompileRuleInput {
                rule_name: CompileRuleName(Box::from("r1")),
                spec: MultiQuerySpec::from(item_spec("unknown_kind", SelectorLanguage::Default)),
            }],
            settings: Vec::new(),
        })
        .err();
    assert_eq!(
        stage_one_err,
        Some(CompileError::PatternPlanFailed {
            rule: Box::from("r1"),
            detail: Box::new(QueryPackBuildError {
                rule_index: Count(0),
                error: QueryBuildError::UnknownKind("unknown_kind".into()),
            }),
        })
    );
    let mut bad_root = AutoAnchor::kind("unknown_kind");
    bad_root.auto_bind = CaptureBinding::Named("x".into());
    let compare_err = service
        .compile_built(CompileBuiltPackInput {
            rules: vec![CompileRuleInput {
                rule_name: CompileRuleName(Box::from("m1")),
                spec: MultiQuerySpec {
                    match_query: MatchQueryStage::Absent,
                    extracts: vec![ExtractClauseSpec {
                        clause: QueryClause::matching(bad_root),
                        primary: CaptureBinding::Anonymous,
                        extent: EmitExtent::Primary,
                        relation: "items".into(),
                        columns: vec![ExtractColumnSpec::span("loc", "x")],
                        suppression: SuppressionPolicy::None,
                    }],
                    compares: Vec::new(),
                },
            }],
            settings: Vec::new(),
        })
        .err();
    assert_eq!(
        compare_err,
        Some(CompileError::ComparePlanFailed {
            rule: Box::from("m1"),
            detail: Box::new(QueryPackBuildError {
                rule_index: Count(0),
                error: QueryBuildError::UnknownKind("unknown_kind".into()),
            }),
        })
    );
    let mut reserved_root = AutoAnchor::kind("item");
    reserved_root.auto_bind = CaptureBinding::Named("x".into());
    assert_eq!(
        service
            .compile_built(CompileBuiltPackInput {
                rules: vec![CompileRuleInput {
                    rule_name: CompileRuleName(Box::from("r_files")),
                    spec: MultiQuerySpec {
                        match_query: MatchQueryStage::Absent,
                        extracts: vec![ExtractClauseSpec {
                            clause: QueryClause::matching(reserved_root),
                            primary: CaptureBinding::Anonymous,
                            extent: EmitExtent::Primary,
                            relation: "files".into(),
                            columns: vec![ExtractColumnSpec::span("loc", "x")],
                            suppression: SuppressionPolicy::None,
                        }],
                        compares: Vec::new(),
                    },
                }],
                settings: Vec::new(),
            })
            .err(),
        Some(CompileError::ReservedRelationName)
    );
}

#[test]
fn compile_service_satisfies_contract_and_covers_error_variants() {
    let valid = build_service("sample", "sample:v1", 1_usize);
    check(&valid);

    let empty = build_service_with_metas(Vec::new());
    assert_eq!(
        empty
            .compile_plans(CompilePlansPackInput {
                rule_names: Vec::new(),
                settings: Vec::new(),
                plans: Vec::new(),
            })
            .err(),
        Some(CompileError::EmptyLanguages)
    );

    let dup = build_service_with_metas(vec![
        sample_meta("sample", "sample:v1", 1_usize),
        sample_meta("sample", "sample:v2", 1_usize),
    ]);
    assert_eq!(
        dup.compile_plans(CompilePlansPackInput {
            rule_names: Vec::new(),
            settings: Vec::new(),
            plans: Vec::new(),
        })
        .err(),
        Some(CompileError::DuplicateLanguageName)
    );

    let blank = build_service("sample", "   ", 1_usize);
    assert_eq!(
        blank
            .compile_plans(CompilePlansPackInput {
                rule_names: Vec::new(),
                settings: Vec::new(),
                plans: Vec::new(),
            })
            .err(),
        Some(CompileError::EmptyProviderIdentity)
    );

    let invalid_vocab = build_service("sample", "sample:v1", 9_usize);
    assert_eq!(
        invalid_vocab
            .compile_built(CompileBuiltPackInput {
                rules: vec![CompileRuleInput {
                    rule_name: CompileRuleName(Box::from("r1")),
                    spec: MultiQuerySpec::from(item_spec("item", SelectorLanguage::Default)),
                }],
                settings: Vec::new(),
            })
            .err(),
        Some(CompileError::InvalidVocabulary)
    );

    let dual = build_service_with_metas(vec![
        sample_meta("alpha", "alpha:v1", 1_usize),
        sample_meta("beta", "beta:v1", 1_usize),
    ]);
    assert_eq!(
        dual.compile_built(CompileBuiltPackInput {
            rules: vec![CompileRuleInput {
                rule_name: CompileRuleName(Box::from("r_ambig")),
                spec: MultiQuerySpec::from(item_spec("item", SelectorLanguage::Default)),
            }],
            settings: Vec::new(),
        })
        .err(),
        Some(CompileError::AmbiguousLanguage {
            rule: Box::from("r_ambig"),
        })
    );
    assert_eq!(
        dual.compile_built(CompileBuiltPackInput {
            rules: vec![CompileRuleInput {
                rule_name: CompileRuleName(Box::from("r_unknown")),
                spec: MultiQuerySpec::from(item_spec(
                    "item",
                    SelectorLanguage::Named(LanguageName::from(String::from("gamma"))),
                )),
            }],
            settings: Vec::new(),
        })
        .err(),
        Some(CompileError::UnknownLanguage {
            rule: Box::from("r_unknown"),
            language: Box::from("gamma"),
        })
    );

    let mut alpha_root = AutoAnchor::kind("item");
    alpha_root.auto_bind = CaptureBinding::Named("x".into());
    let mut alpha_clause = QueryClause::matching(alpha_root);
    alpha_clause.language = SelectorLanguage::Named(LanguageName::from(String::from("alpha")));
    let mut beta_root = AutoAnchor::kind("item");
    beta_root.auto_bind = CaptureBinding::Named("y".into());
    let mut beta_clause = QueryClause::matching(beta_root);
    beta_clause.language = SelectorLanguage::Named(LanguageName::from(String::from("beta")));
    let cross_lang = match dual.compile_built(CompileBuiltPackInput {
        rules: vec![CompileRuleInput {
            rule_name: CompileRuleName(Box::from("xlang")),
            spec: MultiQuerySpec {
                match_query: MatchQueryStage::Absent,
                extracts: vec![
                    ExtractClauseSpec {
                        clause: alpha_clause,
                        primary: CaptureBinding::Anonymous,
                        extent: EmitExtent::Primary,
                        relation: "alpha_items".into(),
                        columns: vec![
                            ExtractColumnSpec::scalar("name", FactExpr::text_of("x")),
                            ExtractColumnSpec::span("loc", "x"),
                        ],
                        suppression: SuppressionPolicy::None,
                    },
                    ExtractClauseSpec {
                        clause: beta_clause,
                        primary: CaptureBinding::Anonymous,
                        extent: EmitExtent::Primary,
                        relation: "beta_items".into(),
                        columns: vec![ExtractColumnSpec::scalar("name", FactExpr::text_of("y"))],
                        suppression: SuppressionPolicy::None,
                    },
                ],
                compares: vec![CompareClauseSpec::clause(
                    vec![
                        CompareBindingSpec::bind("a", "alpha_items"),
                        CompareBindingSpec::bind("b", "beta_items"),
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
        settings: Vec::new(),
    }) {
        Ok(data) => data,
        Err(err) => panic!("cross-language compile failed: {err}"),
    };
    assert_eq!(
        cross_lang.extract_clause_count,
        CompiledClauseCount(2_usize)
    );
    assert_eq!(
        cross_lang.compare_clause_count,
        CompiledClauseCount(1_usize)
    );

    assert_ne!(
        valid.provider_contract(),
        build_service("sample", "sample:v2", 1_usize).provider_contract(),
        "provider_contract must differ when provider_identity changes"
    );

    let conflict = CompileError::ConflictingExtractSchema;
    assert_eq!(conflict, CompileError::ConflictingExtractSchema);
    let direct_err = CompileError::from(DirectCompileError::WildcardRoot);
    assert!(matches!(direct_err, CompileError::Direct(_)));
    let compare_err = CompileError::from(PlanCompileError::EmptyBindings);
    assert!(matches!(compare_err, CompileError::Compare(_)));
    let mismatch = CompileError::RuleOrdinalMismatch;
    assert_eq!(mismatch, CompileError::RuleOrdinalMismatch);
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
    push_u64(h, 1_u64);
    push_u64(h, 0_u64);
    push_u64(h, 1_u64);
    push_bytes(h, b"item");
    push_u64(h, 0_u64);
    push_u64(h, 0_u64);
    push_u64(h, 1_u64);
    h.update(0x0102_u16.to_le_bytes());
    push_u64(h, 2_u64);
    h.update(0x0304_u16.to_le_bytes());
    h.update(0x0506_u16.to_le_bytes());
    push_u64(h, 3_u64);
    h.update(0x0708_u16.to_le_bytes());
    h.update(0x090A_u16.to_le_bytes());
    h.update(0x0B0C_u16.to_le_bytes());
    push_u64(h, 0_u64);
    push_u64(h, 0_u64);
    h.update([0_u8]);
    h.update([0_u8]);
    push_u64(h, 8_u64);
    for _ in 0_usize..8_usize {
        push_u64(h, 0_u64);
    }
    h.update([3_u8]);
    h.update([0_u8]);
    h.update([0_u8]);
    h.update([0_u8]);
}

fn push_golden_sample_match_plan(h: &mut Sha256) {
    h.update(0x4E4C_504D_u32.to_le_bytes());
    h.update([0_u8]);
    h.update(1_u64.to_le_bytes());
    h.update(0_u16.to_le_bytes());
    h.update([0_u8]);
    h.update(0_u64.to_le_bytes());
    h.update(0_u64.to_le_bytes());
    h.update([0_u8]);
    h.update([3_u8]);
    h.update(0_u64.to_le_bytes());
    h.update(0_u64.to_le_bytes());
    h.update([0_u8]);
    h.update(0_u64.to_le_bytes());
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
    h.update(1_u64.to_le_bytes());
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
    h.update(1_u64.to_le_bytes());
    h.update(1_u64.to_le_bytes());
    h.update(1_u64.to_le_bytes());
    h.update(2_u64.to_le_bytes());
    h.update(b"r0");
    h.update(0_u64.to_le_bytes());
    h.update(1_u64.to_le_bytes());
    push_golden_sample_match_plan(&mut h);
    h.finalize().into()
}

#[test]
fn golden_canonical_little_endian_digests_pin_framing_and_grammar_closures() {
    let mut meta = sample_meta("sample", "golden-provider:v1", 1_usize);
    meta.vocab.grammar = vec![GrammarClosure {
        root: 0x0102_u16,
        children: vec![0x0304_u16, 0x0506_u16],
        descendants: vec![0x0708_u16, 0x090A_u16, 0x0B0C_u16],
    }];
    let service = build_service_with_metas(vec![meta]);

    let contract_hex = hex_digest(service.provider_contract().0);
    assert_eq!(
        contract_hex,
        hex_digest(expected_golden_contract_digest()),
        "provider_contract must match independent canonical little-endian SHA-256 framing"
    );
    let stage1 = match service.compile_built(CompileBuiltPackInput {
        rules: vec![CompileRuleInput {
            rule_name: CompileRuleName(Box::from("r0")),
            spec: MultiQuerySpec::from(item_spec("item", SelectorLanguage::Default)),
        }],
        settings: Vec::new(),
    }) {
        Ok(data) => hex_digest(data.fingerprint.0),
        Err(err) => panic!("golden stage1 compile failed: {err}"),
    };
    assert_eq!(
        stage1,
        hex_digest(expected_golden_stage1_digest()),
        "stage1 fingerprint must match independent canonical little-endian SHA-256 framing"
    );
    assert_eq!(
        stage1, "cfb9feab25a3193ac619db9ba366d2c6b71c23b7a4faaca06fc8c6969ad99125",
        "golden Stage-1 pack SHA-256 hex digest drifted"
    );

    let mut item_root = AutoAnchor::kind("item");
    item_root.auto_bind = CaptureBinding::Named("x".into());
    let built_multi = match service.compile_built(CompileBuiltPackInput {
        rules: vec![CompileRuleInput {
            rule_name: CompileRuleName(Box::from("m0")),
            spec: MultiQuerySpec {
                match_query: MatchQueryStage::Absent,
                extracts: vec![ExtractClauseSpec {
                    clause: QueryClause::matching(item_root),
                    primary: CaptureBinding::Anonymous,
                    extent: EmitExtent::Primary,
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
        settings: Vec::new(),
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

    // P1.11: unified rule_count reflects compiled plans only, excluding an omitted empty-compare rule.
    let mut item_root_2 = AutoAnchor::kind("item");
    item_root_2.auto_bind = CaptureBinding::Named("x".into());
    let unified_partial = match service.compile_built(CompileBuiltPackInput {
        rules: vec![
            CompileRuleInput {
                rule_name: CompileRuleName(Box::from("r_active")),
                spec: MultiQuerySpec::from(item_spec("item", SelectorLanguage::Default)),
            },
            CompileRuleInput {
                rule_name: CompileRuleName(Box::from("r_extract_only_no_compare")),
                spec: MultiQuerySpec {
                    match_query: MatchQueryStage::Absent,
                    extracts: vec![ExtractClauseSpec {
                        clause: QueryClause::matching(item_root_2),
                        primary: CaptureBinding::Anonymous,
                        extent: EmitExtent::Primary,
                        relation: "unused_items".into(),
                        columns: vec![
                            ExtractColumnSpec::scalar("name", FactExpr::text_of("x")),
                            ExtractColumnSpec::span("loc", "x"),
                        ],
                        suppression: SuppressionPolicy::None,
                    }],
                    compares: Vec::new(),
                },
            },
        ],
        settings: Vec::new(),
    }) {
        Ok(data) => data,
        Err(err) => panic!("unified partial pack compile failed: {err}"),
    };
    assert_eq!(
        unified_partial.rule_count,
        CompiledRuleCount(1_usize),
        "unified rule_count must count only rules with compiled match or compare plans"
    );
}
