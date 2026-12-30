//! Check captured top-level `PatternLowerServicePort` contract.

use instrumentation::Off;
use ryo_plan::pattern_lower::{factory as lower_factory, interface::PatternLowerServicePort as _};
use ryo_plan::pattern_plan::{
    concepts::pattern_lowerer::factory as lowerer_factory, types::CaptureMode,
};
use ryo_relations::description::types::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers, KindVocabulary,
    KindWord, LanguageName, MultiValuedFields, ProviderCapabilities, RawNameNormalization,
    StringDecodedSource, SyntaxPropertyMask,
};
use ryo_ryoql::pattern::interface::PatternServicePort as _;
use ryo_ryoql::pattern::types::PatternLibrary;
use ryo_table::table::types::Count;

#[test]
fn pattern_lower_contract() {
    let vocabulary = KindVocabulary {
        grammar: Vec::new(),
        roots: Vec::new(),
        language: LanguageName::from(String::from("unit")),
        kinds: vec![KindWord::from(String::from("root"))],
        fields: Vec::new(),
        fixed: Vec::new(),
    };
    let tokens = ryo_ryoql::query_tokens::factory::new(Off);
    let parser = ryo_ryoql::factory::new(tokens, PatternLibrary::empty(), Off);
    let rule = parser
        .parse("match x: root where x.source = abc; emit x suppress attributes(whole);".into())
        .expect("parsed");
    let lower = lower_factory::new(lowerer_factory::new(Off), Off);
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
    let plan = lower
        .lower_rule(&rule, &vocabulary, Count(1), capabilities)
        .expect("lowered");
    assert_eq!(plan.first.root.capture, CaptureMode::Project);
    assert_eq!(lower.explain_plan(&plan).clauses, Count(1));
}
