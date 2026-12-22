//! Coordinates, text and expression keys have disjoint domains.
use super::schema::ScalarDomain;
use super::types::{MatchProperty, MatchValue};
use ryo_relations::description::types::SyntaxProperty;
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
