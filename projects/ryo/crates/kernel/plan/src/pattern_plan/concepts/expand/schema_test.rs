//! Proof of disjunctive `@pattern`, inline `{ ... } | { ... }`, and `contains_self` expansion.
use super::schema::{ExpandedAxis, ExpandedShapes, SelfAliasMap};
use crate::pattern_plan::types::PatternFault;
use instrumentation::Off;
use rustc_hash::FxHashSet;
use ryo_relations::description::types::{FieldWord, KindVocabulary, KindWord, LanguageName};
use ryo_ryoql::pattern::interface::PatternServicePort as _;
use ryo_ryoql::pattern::types::{PatternLibrary, Quantifier};

fn vocab() -> KindVocabulary {
    KindVocabulary {
        grammar: Vec::new(),
        roots: Vec::new(),
        language: LanguageName::from(String::from("test")),
        kinds: ["func", "block", "return", "call", "scope"]
            .map(|word| KindWord::from(word.to_owned()))
            .to_vec(),
        fields: ["", "body", "arg"]
            .map(|word| FieldWord::from(word.to_owned()))
            .to_vec(),
        fixed: Vec::new(),
    }
}

#[test]
fn expands_disjunction_demorgan_and_contains_self() {
    let parser = ryo_ryoql::factory::new(
        ryo_ryoql::query_tokens::factory::new(Off),
        PatternLibrary::empty(),
        Off,
    );
    let vocabulary = vocab();

    let rule = parser
        .parse("pattern target = call { arg: return } | return; match f: func { not exists body: @target }; emit f;".into())
        .expect("parse disjunctive not exists");
    let ExpandedShapes(shapes) = ExpandedShapes::try_from((
        &rule.first.root,
        rule.patterns.as_slice(),
        &vocabulary,
        5_usize.into(),
        &mut FxHashSet::default(),
    ))
    .expect("demorgan expand");
    assert_eq!(shapes.len(), 1);
    assert_eq!(shapes[0].edges.len(), 2);
    assert_eq!(shapes[0].edges[0].seal, Quantifier::Absent);
    assert_eq!(shapes[0].edges[1].seal, Quantifier::Absent);

    let self_rule = parser
        .parse("match f: func { body: contains_self outside(scope) r: return }; emit r;".into())
        .expect("parse field contains_self");
    let ExpandedShapes(self_shapes) = ExpandedShapes::try_from((
        &self_rule.first.root,
        self_rule.patterns.as_slice(),
        &vocabulary,
        5_usize.into(),
        &mut FxHashSet::default(),
    ))
    .expect("expand field contains_self");
    assert_eq!(self_shapes.len(), 2);
    assert!(matches!(
        self_shapes[0].edges[0].axis,
        ExpandedAxis::Field(_)
    ));
    assert_eq!(
        self_shapes[1].edges[0].target.edges[0].axis,
        ExpandedAxis::Contains
    );

    let alias_rule = parser
        .parse("match e: block | return { contains_self r: return }; emit r;".into())
        .expect("parse standalone contains_self");
    let ExpandedShapes(alias_shapes) = ExpandedShapes::try_from((
        &alias_rule.first.root,
        alias_rule.patterns.as_slice(),
        &vocabulary,
        5_usize.into(),
        &mut FxHashSet::default(),
    ))
    .expect("expand standalone contains_self");
    assert_eq!(alias_shapes.len(), 2);
    let SelfAliasMap(aliases) = SelfAliasMap::from(&alias_shapes[0]);
    assert_eq!(aliases.get(&"r".into()).map(AsRef::as_ref), Some("e"));

    let bad_first = parser
        .parse("pattern target = call { arg: return } | return; match f: func { first body: @target }; emit f;".into())
        .expect("parse first over disjunction");
    let fault = ExpandedShapes::try_from((
        &bad_first.first.root,
        bad_first.patterns.as_slice(),
        &vocabulary,
        5_usize.into(),
        &mut FxHashSet::default(),
    ));
    assert!(matches!(fault, Err(PatternFault::Element)));
}

#[test]
fn prunes_disjoint_contains_self_and_validates_absent_self_exclusions() {
    let parser = ryo_ryoql::factory::new(
        ryo_ryoql::query_tokens::factory::new(Off),
        PatternLibrary::empty(),
        Off,
    );
    let vocabulary = vocab();

    // Disjoint parent (`func`) vs target (`return`) prunes the unsatisfiable self branch.
    let disjoint = parser
        .parse("match f: func { contains_self r: return }; emit r;".into())
        .expect("disjoint contains_self");
    let ExpandedShapes(shapes) = ExpandedShapes::try_from((
        &disjoint.first.root,
        disjoint.patterns.as_slice(),
        &vocabulary,
        5_usize.into(),
        &mut FxHashSet::default(),
    ))
    .expect("pruned self branch");
    assert_eq!(shapes.len(), 1);
    assert_eq!(shapes[0].edges[0].axis, ExpandedAxis::Contains);

    // `not exists contains_self return` on plain overlapping parent narrows parent kinds cleanly.
    let absent_plain = parser
        .parse("match s: block | return { not exists contains_self return }; emit s;".into())
        .expect("absent plain contains_self");
    let ExpandedShapes(narrowed) = ExpandedShapes::try_from((
        &absent_plain.first.root,
        absent_plain.patterns.as_slice(),
        &vocabulary,
        5_usize.into(),
        &mut FxHashSet::default(),
    ))
    .expect("narrowed parent kinds");
    assert_eq!(narrowed.len(), 1);
    assert_eq!(
        narrowed[0].head,
        super::schema::ExpandedHead::Resolved(vec![1_u16.into()])
    );

    // `not exists contains_self` on overlapping target with edges is rejected soundly.
    let absent_complex = parser
        .parse(
            "match s: block | call { not exists contains_self call { arg: return } }; emit s;"
                .into(),
        )
        .expect("absent complex contains_self");
    let err = ExpandedShapes::try_from((
        &absent_complex.first.root,
        absent_complex.patterns.as_slice(),
        &vocabulary,
        5_usize.into(),
        &mut FxHashSet::default(),
    ));
    assert!(matches!(err, Err(PatternFault::Element)));
}
