//! Coordinates, text and expression keys have disjoint domains.
use super::interface::PatternPlanServicePort as _;
use super::schema::ScalarDomain;
use super::types::{
    CaptureMode, Comparison, MatchProperty, MatchValue, PatternFault, StructuralTest,
};
use instrumentation::Off;
use ryo_relations::description::types::{
    FieldWord, FixedName, KindVocabulary, KindWord, LanguageName, SyntaxProperty,
};
use ryo_ryoql::pattern::types::PatternLibrary;

#[test]
fn disjoint_domains() {
    let classify = |property| ScalarDomain::from(&MatchValue::Read(0_usize.into(), property));
    assert_eq!(classify(MatchProperty::Start), ScalarDomain::Number);
    assert_eq!(classify(MatchProperty::Text), ScalarDomain::Text);
    assert_eq!(
        classify(MatchProperty::Fact(SyntaxProperty::ExpressionKey)),
        ScalarDomain::Expression
    );
}

#[test]
fn lowers_correlated_not_exists_joins_and_file_stream_or_groups() {
    let vocabulary = KindVocabulary {
        grammar: Vec::new(),
        roots: Vec::new(),
        language: LanguageName::from(String::from("test")),
        kinds: vec![
            KindWord::from("assign".to_owned()),
            KindWord::from("name".to_owned()),
            KindWord::from("block".to_owned()),
        ],
        fields: vec![
            FieldWord::from("target".to_owned()),
            FieldWord::from("value".to_owned()),
            FieldWord::from("body".to_owned()),
        ],
        fixed: vec![FixedName::from("=".to_owned())],
    };
    let parser = ryo_ryoql::factory::new(
        ryo_ryoql::query_tokens::factory::new(Off),
        PatternLibrary::default(),
        Off,
    );
    let planner = crate::factory::new(parser, Off);

    let plan = planner
        .lower(
            "
            match a: assign {
                target: t: name,
                not exists value: contains r: name where r.static_name = t.static_name and r.start > a.start
            } where (first_in_file(t.static_name) = t.static_name or prev_in_file(lower(t.static_name)) = lower(t.static_name));
            emit a;
            "
            .into(),
            &vocabulary,
            3_usize.into(),
        )
        .expect("correlated not exists + file stream or group");
    assert_eq!(plan.first.root.capture, CaptureMode::Project);
    assert_eq!(
        plan.first.root.edges[0].target.capture,
        CaptureMode::Operand(1_usize.into())
    );
    let join_tests = &plan.first.root.edges[1].target.edges[0].target.tests;
    assert_eq!(join_tests.len(), 2);
    assert!(matches!(
        &join_tests[0],
        StructuralTest::Join {
            other_slot,
            other_prop: MatchProperty::Fact(SyntaxProperty::StaticName),
            self_prop: MatchProperty::Fact(SyntaxProperty::StaticName),
            comparison: Comparison::Equal,
        } if other_slot.0 == 1
    ));
    assert!(matches!(
        &join_tests[1],
        StructuralTest::Join {
            other_slot,
            other_prop: MatchProperty::Start,
            self_prop: MatchProperty::Start,
            comparison: Comparison::Greater,
        } if other_slot.0 == 0
    ));
    assert_eq!(plan.first.or_groups.len(), 1);

    // Reject forward reference to a sibling bound in a later edge.
    let later_sibling = planner.lower(
        "
        match a: assign {
            not exists value: contains r: name where r.static_name = t.static_name,
            target: t: name
        };
        emit a;
        "
        .into(),
        &vocabulary,
        3_usize.into(),
    );
    assert!(matches!(later_sibling, Err(PatternFault::Binding(w)) if w.as_ref() == "t"));

    // Reject unbound capture inside correlated not exists.
    let unbound = planner.lower(
        "
        match a: assign {
            not exists value: contains r: name where r.static_name = ghost.static_name
        };
        emit a;
        "
        .into(),
        &vocabulary,
        3_usize.into(),
    );
    assert!(matches!(unbound, Err(PatternFault::Binding(w)) if w.as_ref() == "ghost"));
}
