//! Contract proofs for the internal `builder` sub-concept.

use super::factory;
use super::interface::BuilderServicePort;
use crate::compare_plan::concepts::compare_lowerer;
use crate::compare_plan::types::StageOneMatch;
use crate::pattern_lower;
use crate::pattern_plan::concepts::pattern_lowerer;
use crate::pattern_plan::types::CaptureMode;
use crate::query_builder::types::{
    CaptureBinding, EmitExtent, MatchQueryStage, MultiQuerySpec, NodeAnchor, QueryClause,
    QuerySpec, RuleArm, SuppressionPolicy,
};
use instrumentation::Off;
use ryo_relations::description::types::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers, KindVocabulary,
    KindWord, LanguageName, MultiValuedFields, ProviderCapabilities, RawNameNormalization,
    StringDecodedSource, SyntaxPropertyMask,
};
use ryo_relations::table::types::Count;

/// Shared contract checker verifying both `BuilderServicePort` operations.
fn check(service: &impl BuilderServicePort) {
    let vocab = KindVocabulary {
        grammar: Vec::new(),
        roots: Vec::new(),
        language: LanguageName::from(String::from("unit")),
        kinds: vec![KindWord::from(String::from("item"))],
        fields: Vec::new(),
        fixed: Vec::new(),
    };
    let caps = ProviderCapabilities {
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
    let mut root = NodeAnchor::kind("item");
    root.node_bind = CaptureBinding::Named("x".into());
    let spec = QuerySpec::of(RuleArm::Emit {
        clause: QueryClause::matching(root),
        primary: "x".into(),
        extent: EmitExtent::Primary,
        suppression: SuppressionPolicy::None,
    });
    let plan = service
        .build_match(&spec, &vocab, Count(1_usize), caps)
        .expect("core lowers minimal node query");
    assert!(plan.alternatives.is_empty());
    assert_eq!(plan.first.root.capture, CaptureMode::Project);

    let multi = MultiQuerySpec {
        match_query: MatchQueryStage::Present(spec),
        ..MultiQuerySpec::empty()
    };
    let qplan = service
        .build_query(&multi, &vocab, Count(1_usize), &[], caps)
        .expect("core lowers minimal multi query");
    assert!(matches!(qplan.match_plan, StageOneMatch::Present(_)));
    assert!(qplan.extract_plan.clauses.is_empty());
    assert!(qplan.compare_plan.clauses.is_empty());
}

#[test]
fn core_builds_minimal_node_and_multi_query() {
    let pat = pattern_lower::factory::new(pattern_lowerer::factory::new(Off), Off);
    let cmp_pat = pattern_lower::factory::new(pattern_lowerer::factory::new(Off), Off);
    let cmp = compare_lowerer::factory::new(cmp_pat, Off);
    let core = factory::new(pat, cmp, Off);
    check(&core);
}
