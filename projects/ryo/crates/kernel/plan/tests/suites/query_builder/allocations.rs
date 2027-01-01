//! Allocation budget check for `ryo_plan::query_builder::factory::new`.

use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use ryo_plan::compare_plan::concepts::compare_lowerer;
use ryo_plan::pattern_lower;
use ryo_plan::pattern_plan::concepts::pattern_lowerer;
use ryo_plan::query_builder::factory;
use ryo_plan::query_builder::interface::QueryBuilderServicePort as _;
use ryo_plan::query_builder::schema::{
    AutoAnchor, CaptureBinding, CompareValueExpr, EmitExtent, QueryClause, QuerySpec, RuleArm,
};
use ryo_plan::query_builder::types::{FactExpr, SuppressionPolicy};
use ryo_relations::description::types::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers, KindVocabulary,
    KindWord, LanguageName, MultiValuedFields, ProviderCapabilities, RawNameNormalization,
    StringDecodedSource, SyntaxPropertyMask,
};
use ryo_relations::table::types::Count;
use std::hint;

/// Measure `QueryBuilderServicePort::build_match` with a fresh heap profiler.
fn measure_build_match() {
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
    let core = ryo_plan::query_builder::concepts::builder::factory::new(pat, cmp, Off);
    let builder = factory::new(core, Off);
    let mut root = AutoAnchor::kind("item");
    root.auto_bind = CaptureBinding::Named("x".into());
    let spec = QuerySpec::of(RuleArm::Emit {
        clause: QueryClause::matching(root),
        primary: "x".into(),
        extent: EmitExtent::Primary,
        suppression: SuppressionPolicy::None,
    });
    let _profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    {
        let plan = hint::black_box(
            builder
                .build_match(&spec, &vocab, Count(1_usize), caps)
                .expect("query builds cleanly"),
        );
        assert_eq!(plan.first.root.kinds, [0_u16.into()]);
    }
    let after = HeapStats::get();
    assert_eq!(after.curr_bytes, before.curr_bytes);
    assert!(
        after.total_blocks - before.total_blocks <= 128,
        "allocation budget exceeded: {} blocks",
        after.total_blocks - before.total_blocks
    );
}

/// Verify dropping depth-5,000 right-nested tuples performs zero heap allocations.
fn measure_drop_right_nested_tuples() {
    let mut fact = FactExpr::int(0_i64);
    for idx in 0_i64..5_000_i64 {
        fact = FactExpr::Tuple(vec![FactExpr::int(idx), fact]);
    }
    let mut cmp_val = CompareValueExpr::int(0_i64);
    for idx in 0_i64..5_000_i64 {
        cmp_val = CompareValueExpr::Tuple(vec![CompareValueExpr::int(idx), cmp_val]);
    }
    let _profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    drop(hint::black_box(fact));
    drop(hint::black_box(cmp_val));
    let after = HeapStats::get();
    assert_eq!(
        after.total_blocks - before.total_blocks,
        0_u64,
        "iterative right-nested tuple drop must perform zero heap allocations"
    );
}

ryo_replay::allocation_cases! {
    fn query_builder_retains_zero_bytes_after_lowering() {
        measure_build_match();
    }
    fn drop_deep_right_nested_tuples_performs_zero_heap_allocations() {
        measure_drop_right_nested_tuples();
    }
}
