//! Proof of inline property lowering, `const`-set substitution, and bounded-fact regex guards.
use super::schema::{AppliedProperties, PropertyEnv};
use crate::pattern_plan::types::{
    CaptureMode, Comparison, LineSpatialFilter, MatchElement, MatchProperty, PatternFault,
    StructuralFactValue, StructuralMatch, StructuralTest,
};
use rustc_hash::FxHashSet;
use ryo_relations::description::types::{
    FixedName, KindVocabulary, KindWord, LanguageName, SyntaxProperty,
};
use ryo_ryoql::pattern::types::{
    ConstDefinition, ConstValue, InlineFactValue, NodeProperty, WordSet,
};
use ryo_ryoql::query_tokens::types::WordText;
use std::collections::BTreeMap;

#[test]
fn lowers_const_sets_and_inline_fact_regex_with_allowlist() {
    let vocabulary = KindVocabulary {
        grammar: Vec::new(),
        roots: Vec::new(),
        language: LanguageName::from(String::from("test")),
        kinds: vec![KindWord::from("prop".to_owned())],
        fields: Vec::new(),
        fixed: vec![FixedName::from("==".to_owned())],
    };
    let consts = vec![ConstDefinition {
        name: WordText::from("CODES"),
        value: ConstValue::Words(vec![WordText::from("400"), WordText::from("404")]),
    }];
    let names = vec![WordText::from("a"), WordText::from("t")];
    let aliases = BTreeMap::new();
    let visible: FxHashSet<WordText> = names.iter().cloned().collect();
    let env = PropertyEnv {
        vocabulary: &vocabulary,
        node_count: 1_usize.into(),
        consts: &consts,
        names: &names,
        aliases: &aliases,
        visible: &visible,
    };
    let mut shape = StructuralMatch {
        element: MatchElement::Node,
        kinds: vec![0_u16.into()],
        line_spatial: LineSpatialFilter::Any,
        tests: Vec::new(),
        edges: Vec::new(),
        capture: CaptureMode::Local,
    };
    let AppliedProperties = AppliedProperties::try_from((
        &env,
        &[
            NodeProperty::Fact {
                property: WordText::from("static_name"),
                operator: WordText::from("matches"),
                value: InlineFactValue::Bytes(WordText::from("^4[0-9]{2}$")),
            },
            NodeProperty::Fact {
                property: WordText::from("static_name"),
                operator: WordText::from("in"),
                value: InlineFactValue::ByteSet(WordSet::Const(WordText::from("CODES"))),
            },
        ][..],
        &mut shape,
    ))
    .expect("allowed inline fact regex and const set");
    assert_eq!(shape.tests.len(), 2);
    assert!(matches!(
        &shape.tests[0],
        StructuralTest::Fact {
            property: SyntaxProperty::StaticName,
            comparison: Comparison::Matches,
            value: StructuralFactValue::Bytes(pat),
        } if pat.as_ref() == "^4[0-9]{2}$"
    ));

    let refused = AppliedProperties::try_from((
        &env,
        &[NodeProperty::Fact {
            property: WordText::from("pattern_status"),
            operator: WordText::from("matches"),
            value: InlineFactValue::Bytes(WordText::from("ok")),
        }][..],
        &mut shape,
    ));
    assert!(matches!(refused, Err(PatternFault::Element)));
}

#[test]
fn lowers_inline_correlated_joins_and_rejects_unbound() {
    let vocabulary = KindVocabulary {
        grammar: Vec::new(),
        roots: Vec::new(),
        language: LanguageName::from(String::from("test")),
        kinds: vec![KindWord::from("prop".to_owned())],
        fields: Vec::new(),
        fixed: vec![FixedName::from("==".to_owned())],
    };
    let names = vec![WordText::from("a"), WordText::from("t")];
    let aliases = BTreeMap::new();
    let visible: FxHashSet<WordText> = names.iter().cloned().collect();
    let env = PropertyEnv {
        vocabulary: &vocabulary,
        node_count: 1_usize.into(),
        consts: &[],
        names: &names,
        aliases: &aliases,
        visible: &visible,
    };
    let mut join_shape = StructuralMatch {
        element: MatchElement::Node,
        kinds: vec![0_u16.into()],
        line_spatial: LineSpatialFilter::Any,
        tests: Vec::new(),
        edges: Vec::new(),
        capture: CaptureMode::Local,
    };
    let AppliedProperties = AppliedProperties::try_from((
        &env,
        &[NodeProperty::Join {
            self_prop: WordText::from("static_name"),
            operator: WordText::from("="),
            other: WordText::from("t"),
            other_prop: WordText::from("static_name"),
        }][..],
        &mut join_shape,
    ))
    .expect("valid correlated outer join");
    assert!(matches!(
        &join_shape.tests[0],
        StructuralTest::Join {
            other_slot,
            other_prop: MatchProperty::Fact(SyntaxProperty::StaticName),
            self_prop: MatchProperty::Fact(SyntaxProperty::StaticName),
            comparison: Comparison::Equal,
        } if usize::from(*other_slot) == 1
    ));

    let unbound = AppliedProperties::try_from((
        &env,
        &[NodeProperty::Join {
            self_prop: WordText::from("static_name"),
            operator: WordText::from("="),
            other: WordText::from("missing"),
            other_prop: WordText::from("static_name"),
        }][..],
        &mut join_shape,
    ));
    assert!(matches!(unbound, Err(PatternFault::Binding(w)) if w.as_ref() == "missing"));
}
