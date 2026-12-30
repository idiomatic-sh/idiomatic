//! Verify bounded heap allocations for `PatternLowerServicePort`.

use dhat::{HeapStats, Profiler};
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
use std::hint;
use std::io::{self, Write as _};

/// Measure `PatternLowerServicePort::lower_rule` with a fresh heap profiler.
fn measure_pattern_lower() {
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
    let profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    {
        let plan = hint::black_box(
            lower
                .lower_rule(hint::black_box(&rule), &vocabulary, Count(1), capabilities)
                .expect("lowered"),
        );
        assert_eq!(plan.first.root.capture, CaptureMode::Project);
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
        "RYO_DHAT_BMF\tpattern_lower\tmax-bytes={max_bytes}\ttotal-blocks={total_blocks}"
    ));
}

ryo_replay::allocation_cases! {
    fn lowering_pattern_rule_fits_allocation_budget() {
        measure_pattern_lower();
    }
}
