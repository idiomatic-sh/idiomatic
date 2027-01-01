//! Contract tests for `PatternPlanServicePort`.

use super::concepts::pattern_lowerer;
use super::interface::PatternPlanServicePort;
use super::types::CaptureMode;
use crate::compare_plan::concepts::compare_lowerer;
use crate::pattern_lower;
use crate::query_builder;
use crate::query_builder::concepts::builder as builder_core;
use crate::query_builder::schema::{
    AutoAnchor, CaptureBinding, EmitExtent, QueryClause, QuerySpec, RuleArm,
};
use crate::query_builder::types::SuppressionPolicy;
use instrumentation::Off;
use ryo_relations::description::types::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers, KindVocabulary,
    KindWord, LanguageName, MultiValuedFields, ProviderCapabilities, RawNameNormalization,
    StringDecodedSource, SyntaxPropertyMask,
};
use ryo_relations::table::types::Count;

/// Shared contract checker verifying `PatternPlanServicePort`.
fn check(service: &impl PatternPlanServicePort) {
    let vocabulary = KindVocabulary {
        grammar: Vec::new(),
        roots: Vec::new(),
        language: LanguageName::from(String::from("unit")),
        kinds: vec![KindWord::from(String::from("root"))],
        fields: Vec::new(),
        fixed: Vec::new(),
    };
    let capabilities = ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields: MultiValuedFields::EMPTY,
        escape_introducers: EscapeIntroducers::None,
        binding_target_source: BindingTargetSource::MayBeSynthetic,
        scoped_directives: DirectiveSupport::Unsupported,
        binding_root_axis: BindingRootSupport::Unsupported,
    };
    let mut root = AutoAnchor::kind("root");
    root.auto_bind = CaptureBinding::Named("x".into());
    let spec = QuerySpec::of(RuleArm::Emit {
        clause: QueryClause::matching(root),
        primary: "x".into(),
        extent: EmitExtent::Primary,
        suppression: SuppressionPolicy::None,
    });
    let plan = service
        .lower_with_capabilities(&spec, &vocabulary, Count(1_usize), capabilities)
        .expect("lower_with_capabilities");
    assert_eq!(plan.first.root.capture, CaptureMode::Project);
    assert!(plan.alternatives.is_empty());
}

#[test]
fn lowers_typed_query_spec_through_pattern_plan_service() {
    let pat = pattern_lower::factory::new(pattern_lowerer::factory::new(Off), Off);
    let cmp = compare_lowerer::factory::new(Off);
    let core = builder_core::factory::new(pat, cmp, Off);
    let qb = query_builder::factory::new(core, Off);
    let planner = crate::factory::new(qb, Off);
    check(&planner);
}
