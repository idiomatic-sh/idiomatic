//! Verify bounded heap allocations for structural plan lowering.
use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use ryo_plan::pattern_plan::{interface::PatternPlanServicePort as _, types::CaptureMode};
use ryo_relations::description::types::{KindVocabulary, KindWord, LanguageName};
use ryo_ryoql::pattern::types::PatternLibrary;
use std::hint;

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
    let parser = ryo_ryoql::factory::new(tokens, PatternLibrary::default(), Off);
    let planner = ryo_plan::factory::new(parser, Off);
    let _profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    {
        let plan = hint::black_box(
            planner
                .lower(
                    hint::black_box(
                        "match x: root where x.source = abc; emit x suppress attributes(whole);",
                    )
                    .into(),
                    &vocabulary,
                    1_usize.into(),
                )
                .expect("resolved"),
        );
        assert_eq!(plan.first.root.capture, CaptureMode::Project);
        assert_eq!(plan.first.root.kinds, [0_u16.into()]);
    }
    let after = HeapStats::get();
    assert_eq!(after.curr_bytes, before.curr_bytes);
    assert!(
        after.total_blocks - before.total_blocks <= 64,
        "allocation budget exceeded: {} blocks",
        after.total_blocks - before.total_blocks
    );
}

ryo_replay::allocation_cases! {
    fn lowering_structural_projection_fits_allocation_budget() {
        measure_pattern_plan();
    }
}
