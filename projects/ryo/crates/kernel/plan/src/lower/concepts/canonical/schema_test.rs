//! Cases for the ordering used to sort predicates and membership lists.

use super::schema::CanonicalOrder as _;
use ryo_operators::{LiteralText, PlanConstant, PlanExpression};
use std::cmp::Ordering;

#[test]
fn nested_lists_compare_by_first_difference_then_length() {
    let list = |values: &[&str]| {
        PlanExpression::List(vec![PlanExpression::Literal(PlanConstant::List(
            values
                .iter()
                .map(|value| PlanConstant::Text(LiteralText::from((*value).to_owned())))
                .collect(),
        ))])
    };
    let prefix = list(&["a"]);
    let longer = list(&["a", "b"]);
    let later = list(&["z"]);
    assert_eq!(prefix.compare(&longer), Ordering::Less);
    assert_eq!(later.compare(&longer), Ordering::Greater);
    assert_eq!(longer.compare(&list(&["a", "b"])), Ordering::Equal);
}
