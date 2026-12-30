//! Unit tests for DNF expansion, `contains_self`, string transforms, file streams, and inline properties.

use super::super as parent;
use crate::pattern_plan::concepts::pattern_lowerer::factory;
use crate::pattern_plan::concepts::pattern_lowerer::interface::PatternLowererServicePort;
use crate::pattern_plan::types::{
    Comparison, MatchPlan, MatchValue, Navigation, PatternFault, Seal, StructuralFactValue,
    StructuralTest,
};
use instrumentation::Off;
use ryo_relations::description::types::{
    FieldWord, FixedName, KindVocabulary, KindWord, LanguageName, MultiValuedFields, SyntaxProperty,
};
use ryo_ryoql::pattern::interface::PatternServicePort as _;
use ryo_ryoql::pattern::types::PatternLibrary;

fn expansion_vocab() -> KindVocabulary {
    KindVocabulary {
        grammar: Vec::new(),
        roots: Vec::new(),
        language: LanguageName::from(String::from("test")),
        kinds: ["func", "block", "return", "call", "scope", "prop"]
            .map(|word| KindWord::from(word.to_owned()))
            .to_vec(),
        fields: ["", "body", "arg"]
            .map(|word| FieldWord::from(word.to_owned()))
            .to_vec(),
        fixed: vec![FixedName::from("==".to_owned())],
    }
}

fn lower_rule_str(source: &str, vocabulary: &KindVocabulary) -> Result<MatchPlan, PatternFault> {
    let tokens = ryo_ryoql::query_tokens::factory::new(Off);
    let parser = ryo_ryoql::factory::new(tokens, PatternLibrary::empty(), Off);
    let rule = parser.parse(source.into()).map_err(PatternFault::Syntax)?;
    let lowerer = factory::new(Off);
    lowerer.lower_rule(
        &rule,
        vocabulary,
        6_usize.into(),
        parent::default_caps(MultiValuedFields::EMPTY),
    )
}

#[test]
fn expands_demorgan_contains_self_pruning_and_rejects_complex_absent_self() {
    let vocabulary = expansion_vocab();

    let demorgan = lower_rule_str(
        "pattern target = call { arg: return } | return; match f: func { not exists body: @target }; emit f;",
        &vocabulary,
    )
    .expect("demorgan expand");
    assert_eq!(demorgan.alternatives.len(), 0);
    assert_eq!(demorgan.first.root.edges.len(), 2);
    assert_eq!(demorgan.first.root.edges[0].seal, Seal::Absent);
    assert_eq!(demorgan.first.root.edges[1].seal, Seal::Absent);

    let field_self = lower_rule_str(
        "match f: func { body: contains_self outside(scope) r: return }; emit r;",
        &vocabulary,
    )
    .expect("expand field contains_self");
    assert_eq!(field_self.alternatives.len(), 1);
    assert!(matches!(
        field_self.first.root.edges[0].navigation,
        Navigation::Field(_)
    ));
    assert_eq!(
        field_self.alternatives[0].root.edges[0].target.edges[0].navigation,
        Navigation::Descendant
    );

    let disjoint = lower_rule_str(
        "match f: func { contains_self r: return }; emit r;",
        &vocabulary,
    )
    .expect("disjoint contains_self prunes self branch");
    assert_eq!(disjoint.alternatives.len(), 0);
    assert_eq!(
        disjoint.first.root.edges[0].navigation,
        Navigation::Descendant
    );

    let narrowed = lower_rule_str(
        "match s: block | return { not exists contains_self return }; emit s;",
        &vocabulary,
    )
    .expect("absent plain contains_self narrows parent kinds");
    assert_eq!(narrowed.first.root.kinds, [1_u16.into()]);

    assert!(matches!(
        lower_rule_str(
            "match s: block | call { not exists contains_self call { arg: return } }; emit s;",
            &vocabulary,
        ),
        Err(PatternFault::Element)
    ));
    assert!(matches!(
        lower_rule_str(
            "pattern target = call { arg: return } | return; match f: func { first body: @target }; emit f;",
            &vocabulary,
        ),
        Err(PatternFault::Element)
    ));
}

#[test]
fn lowers_string_transforms_file_streams_const_sets_and_inline_fact_regex() {
    let vocabulary = expansion_vocab();
    let plan = lower_rule_str(
        r#"
        const CODES = ["400", "404"];
        match f: func { has x: prop where x.static_name matches "^4[0-9]{2}$" and x.static_name in @CODES }
        where max(lower(x.static_name)) = lower(x.static_name)
          and natural_key(x.static_name) < natural_key("item10")
          and first_in_file(lower(x.static_name)) = lower(x.static_name)
          and prev_in_file(lower(x.static_name)) = lower(x.static_name)
          and prior_count_in_file(x.static_name) >= 0
          and count_in_file(x.static_name) > 0;
        emit x;
        "#,
        &vocabulary,
    )
    .expect("string transforms, file streams, const sets, and inline fact regex");
    let prop_tests = &plan.first.root.edges[0].target.tests;
    assert_eq!(prop_tests.len(), 2);
    assert!(matches!(
        &prop_tests[0],
        StructuralTest::Fact {
            property: SyntaxProperty::StaticName,
            comparison: Comparison::Matches,
            value: StructuralFactValue::Bytes(pat),
        } if pat.as_ref() == "^4[0-9]{2}$"
    ));
    assert!(matches!(
        plan.first.conditions[0].left,
        MatchValue::Maximum(_)
    ));
    assert!(matches!(
        plan.first.conditions[1].left,
        MatchValue::NaturalKey(_)
    ));
    assert!(matches!(
        plan.first.conditions[2].left,
        MatchValue::FirstInFile(_)
    ));
    assert!(matches!(
        plan.first.conditions[3].left,
        MatchValue::PrevInFile(_)
    ));
    assert!(matches!(
        plan.first.conditions[4].left,
        MatchValue::PriorCountInFile(_)
    ));
    assert!(matches!(
        plan.first.conditions[5].left,
        MatchValue::CountInFile(_)
    ));

    for bad in [
        "match x: prop where first_in_file(prev_in_file(x.static_name)) = x.static_name; emit x;",
        "match x: prop where max(first_in_file(x.static_name)) = x.static_name; emit x;",
        r#"match x: prop where x.pattern_status matches "ok"; emit x;"#,
    ] {
        assert!(
            matches!(lower_rule_str(bad, &vocabulary), Err(PatternFault::Element)),
            "{bad}"
        );
    }
}
