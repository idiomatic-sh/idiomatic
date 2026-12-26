//! Proof of scalar and comparison lowering for structural plan conditions.
use super::schema::{AssignedSlot, BoundCondition, BoundOrGroups, ConditionEnv};
use crate::pattern_plan::types::{Comparison, MatchValue, PatternFault};
use ryo_relations::description::types::{KindVocabulary, LanguageName};
use ryo_ryoql::pattern::types::{
    ConstDefinition, ConstValue, WordSet, WrittenComparison, WrittenOrBranches, WrittenValue,
};
use ryo_ryoql::query_tokens::types::WordText;
use std::collections::BTreeMap;

fn empty_vocab() -> KindVocabulary {
    KindVocabulary {
        grammar: Vec::new(),
        roots: Vec::new(),
        language: LanguageName::from(String::from("test")),
        kinds: Vec::new(),
        fields: Vec::new(),
        fixed: Vec::new(),
    }
}

#[test]
fn binds_matching_scalar_comparisons_and_resolves_const_sets() {
    let mut names = vec![WordText::from("x")];
    let aliases = BTreeMap::new();
    let consts = vec![ConstDefinition {
        name: WordText::from("IMMUTABLE"),
        value: ConstValue::Words(vec![WordText::from("int"), WordText::from("str")]),
    }];
    let vocabulary = empty_vocab();
    let mut env = ConditionEnv {
        names: &mut names,
        aliases: &aliases,
        consts: &consts,
        vocabulary: &vocabulary,
        node_count: 0_usize.into(),
    };
    let ok = BoundCondition::try_from((
        &WrittenComparison {
            left: WrittenValue::Property(WordText::from("x"), WordText::from("text")),
            operator: WordText::from("in"),
            right: WrittenValue::ByteSet(WordSet::Const(WordText::from("IMMUTABLE"))),
        },
        &mut env,
    ))
    .expect("valid const set comparison");
    assert_eq!(ok.0.comparison, Comparison::In);
    assert!(matches!(&ok.0.right, MatchValue::ByteSet(vals) if vals.len() == 2));
    assert_eq!(
        usize::from(AssignedSlot::from((&mut *env.names, env.aliases, &WordText::from("x"))).0),
        0
    );

    let err = BoundCondition::try_from((
        &WrittenComparison {
            left: WrittenValue::Property(WordText::from("x"), WordText::from("text")),
            operator: WordText::from("="),
            right: WrittenValue::Number(1_i64.into()),
        },
        &mut env,
    ));
    assert!(matches!(err, Err(PatternFault::Element)));

    let groups = BoundOrGroups::try_from((
        &[WrittenOrBranches(vec![vec![WrittenComparison {
            left: WrittenValue::Property(WordText::from("x"), WordText::from("start")),
            operator: WordText::from("<"),
            right: WrittenValue::Number(10_i64.into()),
        }]])][..],
        &mut env,
    ))
    .expect("valid or group");
    assert_eq!(groups.0.len(), 1);
}

#[test]
fn lowers_string_transforms_text_max_and_file_stream_calls_and_rejects_nesting() {
    let mut names = vec![WordText::from("x")];
    let aliases = BTreeMap::new();
    let vocabulary = empty_vocab();
    let mut env = ConditionEnv {
        names: &mut names,
        aliases: &aliases,
        consts: &[],
        vocabulary: &vocabulary,
        node_count: 0_usize.into(),
    };
    let x_name = WrittenValue::Property(WordText::from("x"), WordText::from("static_name"));
    let lowered = WrittenValue::Call(WordText::from("lower"), vec![x_name.clone()]);
    let nat = WrittenValue::Call(WordText::from("natural_key"), vec![x_name.clone()]);

    let text_max = BoundCondition::try_from((
        &WrittenComparison {
            left: WrittenValue::Call(WordText::from("max"), vec![lowered.clone()]),
            operator: WordText::from("="),
            right: lowered.clone(),
        },
        &mut env,
    ))
    .expect("text max(lower(...))");
    assert!(matches!(text_max.0.left, MatchValue::Maximum(_)));

    let nat_cmp = BoundCondition::try_from((
        &WrittenComparison {
            left: nat,
            operator: WordText::from("<"),
            right: WrittenValue::Call(
                WordText::from("natural_key"),
                vec![WrittenValue::Bytes(WordText::from("item10"))],
            ),
        },
        &mut env,
    ))
    .expect("natural_key comparison");
    assert!(matches!(nat_cmp.0.left, MatchValue::NaturalKey(_)));

    for fn_name in ["first_in_file", "prev_in_file"] {
        let cond = BoundCondition::try_from((
            &WrittenComparison {
                left: WrittenValue::Call(WordText::from(fn_name), vec![lowered.clone()]),
                operator: WordText::from("="),
                right: lowered.clone(),
            },
            &mut env,
        ))
        .expect("file stream text call");
        assert!(matches!(
            cond.0.left,
            MatchValue::FirstInFile(_) | MatchValue::PrevInFile(_)
        ));
    }
    for fn_name in ["prior_count_in_file", "count_in_file"] {
        let cond = BoundCondition::try_from((
            &WrittenComparison {
                left: WrittenValue::Call(WordText::from(fn_name), vec![x_name.clone()]),
                operator: WordText::from(">"),
                right: WrittenValue::Number(0_i64.into()),
            },
            &mut env,
        ))
        .expect("file stream count call");
        assert!(matches!(
            cond.0.left,
            MatchValue::PriorCountInFile(_) | MatchValue::CountInFile(_)
        ));
    }

    // Reject nesting a file-stream function inside another file-stream or window function.
    let nested_stream = BoundCondition::try_from((
        &WrittenComparison {
            left: WrittenValue::Call(
                WordText::from("first_in_file"),
                vec![WrittenValue::Call(
                    WordText::from("prev_in_file"),
                    vec![x_name.clone()],
                )],
            ),
            operator: WordText::from("="),
            right: x_name.clone(),
        },
        &mut env,
    ));
    assert!(matches!(nested_stream, Err(PatternFault::Element)));

    let nested_in_max = BoundCondition::try_from((
        &WrittenComparison {
            left: WrittenValue::Call(
                WordText::from("max"),
                vec![WrittenValue::Call(
                    WordText::from("first_in_file"),
                    vec![x_name.clone()],
                )],
            ),
            operator: WordText::from("="),
            right: x_name,
        },
        &mut env,
    ));
    assert!(matches!(nested_in_max, Err(PatternFault::Element)));
}
