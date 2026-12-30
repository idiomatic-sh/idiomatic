# idiomatic-sh-ryo-plan

Binds parsed structural RyoQL rules against a language's closed `KindVocabulary`, enforcing compile-time structural rails and producing a `MatchPlan` with static `EXPLAIN` cost profiles (`PlanProfile`).

## Usage example

```rust
use instrumentation::Off;
use ryo_plan::pattern_plan::interface::PatternPlanServicePort as _;
use ryo_relations::description::types::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers, KindVocabulary,
    KindWord, LanguageName, MultiValuedFields, ProviderCapabilities, RawNameNormalization,
    StringDecodedSource, SyntaxPropertyMask,
};
use ryo_ryoql::pattern::types::PatternLibrary;

let tokens = ryo_ryoql::query_tokens::factory::new(Off);
let parser = ryo_ryoql::factory::new(tokens, PatternLibrary::empty(), Off);
let lowerer = ryo_plan::pattern_lower::factory::new(
    ryo_plan::pattern_plan::concepts::pattern_lowerer::factory::new(Off),
    Off,
);
let planner = ryo_plan::factory::new(parser, lowerer, Off);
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
let plan = planner
    .lower_with_capabilities(
        "match n: item; emit n;".into(),
        &vocabulary,
        1_usize.into(),
        capabilities,
    )
    .expect("valid plan");
assert_eq!(planner.explain(&plan).clauses, 1_usize.into());
```
