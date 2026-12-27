//! Proof of property, expression, comparison, and disjunction combinators in `pattern::concepts::expressions::schema`.
use super::schema::{ParsedComparison, ParsedProperty};
use crate::pattern::concepts::compare::schema::ParsedOrGroup;
use crate::pattern::schema::AllowInlineFacts;
use crate::pattern::types::{NodeProperty, WrittenValue};
use crate::query_tokens;
use crate::query_tokens::schema::QueryCursor;
use instrumentation::Off;

#[test]
fn parses_properties_comparisons_and_or_groups() {
    let tokens = query_tokens::factory::new(Off);

    let mut prop_cur = QueryCursor::from(r#"text starts_with "pre""#);
    let prop = ParsedProperty::try_from((&mut prop_cur, &tokens, AllowInlineFacts))
        .expect("affix property");
    assert!(matches!(prop.0, NodeProperty::StartsWith(prefix) if prefix.as_ref() == "pre"));

    let mut cmp_cur = QueryCursor::from(r#"(a.text, b.text) in [("x", "y")]"#);
    let cmp = ParsedComparison::try_from((&mut cmp_cur, &tokens)).expect("tuple comparison");
    assert!(matches!(&cmp.0.left, WrittenValue::Tuple(items) if items.len() == 2));

    let mut or_cur = QueryCursor::from("a.start = 1 or b.start = 2)");
    let group = ParsedOrGroup::try_from((&mut or_cur, &tokens)).expect("or group");
    assert_eq!(group.0.0.len(), 2);
}
