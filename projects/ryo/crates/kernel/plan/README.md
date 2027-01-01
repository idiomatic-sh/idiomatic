# idiomatic-sh-ryo-plan

Binds typed structural queries against a language's closed `KindVocabulary`, enforcing compile-time structural rails and producing canonical `MatchPlan` and `QueryPlan` values.

## Usage example

```rust
use instrumentation::Off;
use ryo_plan::compare_plan::concepts::compare_lowerer;
use ryo_plan::pattern_lower;
use ryo_plan::pattern_plan::concepts::pattern_lowerer;
use ryo_plan::pattern_plan::interface::PatternPlanServicePort as _;
use ryo_plan::query_builder;
use ryo_plan::query_builder::concepts::builder as builder_core;
use ryo_plan::query_builder::types::SuppressionPolicy;
use ryo_plan::query_builder::schema::{AutoAnchor, CaptureBinding, EmitExtent, QueryClause, QuerySpec, RuleArm};
use ryo_relations::description::types::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers, KindVocabulary,
    KindWord, LanguageName, MultiValuedFields, ProviderCapabilities, RawNameNormalization,
    StringDecodedSource, SyntaxPropertyMask,
};

let pat_lower = pattern_lower::factory::new(pattern_lowerer::factory::new(Off), Off);
let cmp_lower = compare_lowerer::factory::new(Off);
let core = builder_core::factory::new(pat_lower, cmp_lower, Off);
let qb = query_builder::factory::new(core, Off);
let planner = ryo_plan::factory::new(qb, Off);
let vocabulary = KindVocabulary {
    grammar: Vec::new(),
    roots: Vec::new(),
    language: LanguageName::from("unit".to_owned()),
    kinds: vec![KindWord::from("item".to_owned())],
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
let mut root = AutoAnchor::kind("item");
root.auto_bind = CaptureBinding::Named("n".into());
let spec = QuerySpec::of(RuleArm::Emit {
    clause: QueryClause::matching(root),
    primary: "n".into(),
    extent: EmitExtent::Primary,
    suppression: SuppressionPolicy::None,
});
let plan = planner
    .lower_with_capabilities(&spec, &vocabulary, 1_usize.into(), capabilities)
    .expect("valid plan");
assert!(plan.alternatives.is_empty());
```
