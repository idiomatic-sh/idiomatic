//! External contract checks for `ryo_plan::query_builder::factory::new`.

use instrumentation::Off;
use ryo_plan::compare_plan::concepts::compare_lowerer;
use ryo_plan::pattern_lower;
use ryo_plan::pattern_plan::concepts::pattern_lowerer;
use ryo_plan::pattern_plan::types::CaptureMode;
use ryo_plan::query_builder::factory;
use ryo_plan::query_builder::interface::QueryBuilderServicePort as _;
use ryo_plan::query_builder::types::{
    CaptureBinding, EmitExtent, MatchQueryStage, MultiQuerySpec, NodeAnchor, QueryClause,
    QuerySpec, RuleArm, SuppressionPolicy,
};
use ryo_relations::description::types::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers, KindVocabulary,
    KindWord, LanguageName, MultiValuedFields, ProviderCapabilities, RawNameNormalization,
    StringDecodedSource, SyntaxPropertyMask,
};
use ryo_relations::table::types::Count;

#[test]
fn query_builder_contract_lowers_match_and_multi_query() {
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
    let pat = pattern_lower::factory::new(pattern_lowerer::factory::new(Off), Off);
    let cmp_pat = pattern_lower::factory::new(pattern_lowerer::factory::new(Off), Off);
    let cmp = compare_lowerer::factory::new(cmp_pat, Off);
    let core = ryo_plan::query_builder::concepts::builder::factory::new(pat, cmp, Off);
    let builder = factory::new(core, Off);
    let mut root = NodeAnchor::kind("item");
    root.node_bind = CaptureBinding::Named("x".into());
    let spec = QuerySpec::of(RuleArm::Emit {
        clause: QueryClause::matching(root),
        primary: "x".into(),
        extent: EmitExtent::Primary,
        suppression: SuppressionPolicy::None,
    });
    let plan = builder
        .build_match(&spec, &vocab, Count(1_usize), caps)
        .expect("contract query builds");
    assert_eq!(plan.first.root.capture, CaptureMode::Project);
    let multi = MultiQuerySpec {
        match_query: MatchQueryStage::Present(spec),
        ..MultiQuerySpec::empty()
    };
    let qplan = builder
        .build_query(&multi, &vocab, Count(1_usize), &[], caps)
        .expect("multi query builds");
    assert!(qplan.extract_plan.clauses.is_empty());
}
