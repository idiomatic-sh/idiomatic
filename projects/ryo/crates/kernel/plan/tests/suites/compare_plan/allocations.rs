//! Verify bounded heap allocations for multi-stage query planning.

use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use ryo_plan::compare_plan::{
    concepts::compare_lowerer,
    factory,
    interface::ComparePlanServicePort as _,
    types::{ParameterBindings, StageOneMatch},
};
use ryo_plan::pattern_lower;
use ryo_plan::pattern_plan::concepts::pattern_lowerer;
use ryo_relations::description::types::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers, KindVocabulary,
    KindWord, LanguageName, MultiValuedFields, ProviderCapabilities, RawNameNormalization,
    StringDecodedSource, SyntaxPropertyMask,
};
use ryo_ryoql::pattern::types::PatternLibrary;
use std::hint;
use std::io::{self, Write as _};

/// Measure multi-stage query planning with a fresh heap profiler.
fn measure_compare_plan() {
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
    let pat_lower = pattern_lower::factory::new(pattern_lowerer::factory::new(Off), Off);
    let lowerer = compare_lowerer::factory::new(pat_lower, Off);
    let planner = factory::new(parser, lowerer, Off);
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
    let bindings = ParameterBindings::empty();
    let profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    {
        let plan = hint::black_box(
            planner
                .plan_query_with_capabilities(
                    hint::black_box("match x: root where x.source = abc; emit x;").into(),
                    &vocabulary,
                    1_usize.into(),
                    &[],
                    &bindings,
                    capabilities,
                )
                .expect("planned"),
        );
        assert!(matches!(plan.match_plan, StageOneMatch::Present(_)));
    }
    let after = HeapStats::get();
    drop(profiler);
    let total_blocks = after.total_blocks.saturating_sub(before.total_blocks);
    let max_bytes = after.max_bytes.saturating_sub(before.curr_bytes);
    assert_eq!(after.curr_bytes, before.curr_bytes);
    assert!(
        total_blocks <= 128,
        "allocation budget exceeded: {total_blocks} blocks"
    );
    drop(writeln!(
        io::stdout(),
        "RYO_DHAT_BMF\tcompare_plan\tmax-bytes={max_bytes}\ttotal-blocks={total_blocks}"
    ));
}

ryo_replay::allocation_cases! {
    fn planning_multi_stage_query_fits_allocation_budget() {
        measure_compare_plan();
    }
}
