//! Verify bounded heap allocations for structural plan lowering.
use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use ryo_plan::pattern_plan::{interface::PatternPlanServicePort as _, types::CaptureMode};
use ryo_relations::description::types::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers, KindVocabulary,
    KindWord, LanguageName, MultiValuedFields, ProviderCapabilities, RawNameNormalization,
    StringDecodedSource, SyntaxPropertyMask,
};
use ryo_ryoql::pattern::types::PatternLibrary;
use std::hint;
use std::io::{self, Write as _};

/// Measure structural plan lowering with a fresh heap profiler.
fn measure_pattern_plan() {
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
    let lowerer = ryo_plan::pattern_lower::factory::new(
        ryo_plan::pattern_plan::concepts::pattern_lowerer::factory::new(Off),
        Off,
    );
    let planner = ryo_plan::factory::new(parser, lowerer, Off);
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
    let profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    {
        let plan = hint::black_box(
            planner
                .lower_with_capabilities(
                    hint::black_box(
                        "match x: root where x.source = abc; emit x suppress attributes(whole);",
                    )
                    .into(),
                    &vocabulary,
                    1_usize.into(),
                    capabilities,
                )
                .expect("resolved"),
        );
        assert_eq!(plan.first.root.capture, CaptureMode::Project);
        assert_eq!(plan.first.root.kinds, [0_u16.into()]);
    }
    let after = HeapStats::get();
    drop(profiler);
    let total_blocks = after.total_blocks.saturating_sub(before.total_blocks);
    let max_bytes = after.max_bytes.saturating_sub(before.curr_bytes);
    assert_eq!(after.curr_bytes, before.curr_bytes);
    assert!(
        total_blocks <= 64,
        "allocation budget exceeded: {total_blocks} blocks"
    );
    drop(writeln!(
        io::stdout(),
        "RYO_DHAT_BMF\tpattern_plan\tmax-bytes={max_bytes}\ttotal-blocks={total_blocks}"
    ));
}

ryo_replay::allocation_cases! {
    fn lowering_structural_projection_fits_allocation_budget() {
        measure_pattern_plan();
    }
}
