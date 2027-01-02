//! Heap allocation benchmark for `ryo_plan::factory::new`.

use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use ryo_plan::compare_plan::concepts::compare_lowerer;
use ryo_plan::pattern_lower;
use ryo_plan::pattern_plan::concepts::pattern_lowerer;
use ryo_plan::pattern_plan::interface::PatternPlanServicePort as _;
use ryo_plan::query_builder;
use ryo_plan::query_builder::concepts::builder as builder_core;
use ryo_plan::query_builder::schema::{
    AutoAnchor, CaptureBinding, EmitExtent, QueryClause, QuerySpec, RuleArm,
};
use ryo_plan::query_builder::types::SuppressionPolicy;
use ryo_relations::description::types::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers, KindVocabulary,
    KindWord, LanguageName, MultiValuedFields, ProviderCapabilities, RawNameNormalization,
    StringDecodedSource, SyntaxPropertyMask,
};
use ryo_relations::table::types::Count;
use std::error::Error;
use std::hint;

/// Measure `PatternPlanServicePort::lower_with_capabilities` with a fresh heap profiler.
fn measure_pattern_plan() -> Result<(), Box<dyn Error>> {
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
    let cmp = compare_lowerer::factory::new(Off);
    let core = builder_core::factory::new(pat, cmp, Off);
    let qb = query_builder::factory::new(core, Off);
    let planner = ryo_plan::factory::new(qb, Off);
    let mut root = AutoAnchor::kind("item");
    root.auto_bind = CaptureBinding::Named("x".into());
    let spec = QuerySpec::of(RuleArm::Emit {
        clause: QueryClause::matching(root),
        primary: "x".into(),
        extent: EmitExtent::Primary,
        suppression: SuppressionPolicy::None,
    });
    let profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    {
        let plan = hint::black_box(planner.lower_with_capabilities(
            &spec,
            &vocab,
            Count(1_usize),
            caps,
        )?);
        assert_eq!(plan.first.root.kinds, [0_u16.into()], "expected item kind");
    }
    let after = HeapStats::get();
    drop(profiler);
    assert_eq!(
        after.curr_bytes, before.curr_bytes,
        "pattern plan must retain zero live bytes"
    );
    ryo_replay::emit_allocation_sample(
        "pattern_plan/lower_with_capabilities",
        after.max_bytes.saturating_sub(before.curr_bytes),
        after.total_blocks.saturating_sub(before.total_blocks),
        after.total_bytes.saturating_sub(before.total_bytes),
    );
    Ok(())
}

ryo_replay::allocation_cases! {
    fn pattern_plan_retains_zero_bytes_after_lowering() {
        measure_pattern_plan();
    }
}
