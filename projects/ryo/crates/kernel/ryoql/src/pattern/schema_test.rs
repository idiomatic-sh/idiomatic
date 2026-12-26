//! Proof of structural grammar classification helpers in `pattern::schema`.
use super::schema::{
    AffixKind, BuiltAffixProperty, BuiltClauseExtent, BuiltExtent, BuiltInlineProperty,
    BuiltOccurrenceTest, BuiltSetProperty, ClauseOutput, ConsumedMark, InlineFactMode, Polarity,
    PropertyClass, Punctuation,
};
use super::types::{CaptureName, NodeProperty, OccurrenceTest, WordSet, WrittenExtent};
use crate::query_tokens::schema::QueryCursor;
use crate::query_tokens::types::{ByteOffset, WordText};

#[test]
fn classifies_inline_properties_extents_and_occurrence_modes() {
    let prop = BuiltInlineProperty::try_from((
        WordText::from("source"),
        "=",
        WordText::from("abc"),
        InlineFactMode::ClauseOnly,
        ByteOffset::from(0),
    ))
    .expect("source equality");
    assert!(matches!(prop.0, NodeProperty::Source(value) if value.as_ref() == "abc"));
    assert_eq!(PropertyClass::from("text"), PropertyClass::Reserved);
    assert_eq!(PropertyClass::from("custom_fact"), PropertyClass::Open);

    let set = BuiltSetProperty::try_from((
        WordText::from("op"),
        Polarity::Positive,
        WordSet::Literal(vec![WordText::from("+")]),
        InlineFactMode::ClauseOnly,
        ByteOffset::from(0),
    ))
    .expect("op in set");
    assert!(matches!(
        set.0,
        NodeProperty::OpIn(WordSet::Literal(items)) if items.len() == 1
    ));

    let affix = BuiltAffixProperty::try_from((
        "text",
        AffixKind::Prefix,
        Polarity::Negated,
        WordText::from("_"),
        ByteOffset::from(0),
    ))
    .expect("negated prefix");
    assert!(matches!(affix.0, NodeProperty::NotStartsWith(value) if value.as_ref() == "_"));

    let test = BuiltOccurrenceTest::try_from(("present", ByteOffset::from(0))).expect("present");
    assert_eq!(test.0, OccurrenceTest::Present);
    assert_eq!(
        BuiltOccurrenceTest::try_from(("unknown", ByteOffset::from(4))).err(),
        Some(ByteOffset::from(4))
    );

    let extent = BuiltExtent::try_from(("span", WordText::from("b"), ByteOffset::from(0)))
        .expect("span extent");
    assert!(matches!(extent.0, WrittenExtent::Span(end) if end.as_ref() == "b"));

    let excluded = BuiltClauseExtent::try_from((
        ClauseOutput::Exclude,
        WrittenExtent::Single,
        ByteOffset::from(0),
    ))
    .expect("exclude single");
    assert!(matches!(
        excluded.0,
        WrittenExtent::Exclude(CaptureName::Anonymous)
    ));

    let mut cursor = QueryCursor::from("  ;tail");
    let _mark = ConsumedMark::try_from((&mut cursor, Punctuation(';'))).expect("semicolon");
    assert_eq!(<&str>::from(cursor), "tail");
}
