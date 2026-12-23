//! Check a captured byte-constrained projection.
use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use ryo_plan::pattern_plan::{interface::PatternPlanServicePort as _, types::CaptureMode};
use ryo_relations::description::types::{KindVocabulary, KindWord, LanguageName};

#[test]
fn allocation_budget() {
    if !crate::isolated(concat!(module_path!(), "::allocation_budget")) {
        return;
    }
    let vocabulary = KindVocabulary {
        grammar: Vec::new(),
        roots: Vec::new(),
        language: LanguageName::from(String::from("unit")),
        kinds: vec![KindWord::from(String::from("root"))],
        fields: Vec::new(),
        fixed: Vec::new(),
    };
    let planner = crate::graph::patterns(Off, Off);
    let _profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    {
        let plan = planner
            .lower(
                "match x: root where x.source = abc; emit x suppress attributes(whole);".into(),
                &vocabulary,
                1_usize.into(),
            )
            .expect("resolved");
        assert_eq!(plan.first.root.capture, CaptureMode::Project);
        assert_eq!(plan.first.root.kinds, [0_u16.into()]);
    }
    let after = HeapStats::get();
    assert_eq!(after.curr_bytes, before.curr_bytes);
    assert!(
        after.total_blocks - before.total_blocks <= 32,
        "allocation budget exceeded"
    );
}
