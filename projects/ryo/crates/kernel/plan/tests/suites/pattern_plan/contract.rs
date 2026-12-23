//! Check a captured byte-constrained projection.
use instrumentation::Off;
use ryo_plan::pattern_plan::{interface::PatternPlanServicePort as _, types::CaptureMode};
use ryo_relations::description::types::{KindVocabulary, KindWord, LanguageName};

#[test]
fn bound_projection() {
    let vocabulary = KindVocabulary {
        grammar: Vec::new(),
        roots: Vec::new(),
        language: LanguageName::from(String::from("unit")),
        kinds: vec![KindWord::from(String::from("root"))],
        fields: Vec::new(),
        fixed: Vec::new(),
    };
    let planner = crate::graph::patterns(Off, Off);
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
