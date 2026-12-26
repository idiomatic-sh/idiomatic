//! Check a captured byte-constrained structural projection.
use instrumentation::Off;
use ryo_plan::pattern_plan::{interface::PatternPlanServicePort as _, types::CaptureMode};
use ryo_relations::description::types::{KindVocabulary, KindWord, LanguageName};
use ryo_ryoql::pattern::types::PatternLibrary;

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
    let tokens = ryo_ryoql::query_tokens::factory::new(Off);
    let parser = ryo_ryoql::factory::new(tokens, PatternLibrary::default(), Off);
    let planner = ryo_plan::factory::new(parser, Off);
    let plan = planner
        .lower(
            "match x: root where x.source = abc; emit x suppress attributes(whole);".into(),
            &vocabulary,
            1_usize.into(),
        )
        .expect("resolved");
    assert_eq!(plan.first.root.capture, CaptureMode::Project);
    assert_eq!(plan.first.root.kinds, [0_u16.into()]);
    assert_eq!(planner.explain(&plan).clauses, 1_usize.into());
}
