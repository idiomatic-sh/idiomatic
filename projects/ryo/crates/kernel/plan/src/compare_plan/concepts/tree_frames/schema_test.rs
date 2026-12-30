//! Unit tests for `tree_frames::schema` single-node clone step conversions.

use super::schema::{PlanCompareExprStep, PlanComparePredStep};
use crate::compare_plan::types::{CompareExpr, ComparePredicate};
use ryo_relations::cells::types::Integer;
use ryo_relations::description::types::WordText;

#[test]
fn converts_compare_expr_and_predicate_clone_steps() {
    let expr = CompareExpr::Text(WordText::from("abc"));
    assert!(matches!(
        PlanCompareExprStep::from(&expr),
        PlanCompareExprStep::Leaf(CompareExpr::Text(_))
    ));
    let pred = ComparePredicate::NotExists {
        relation: WordText::from("rel"),
        predicate: Box::new(ComparePredicate::True),
    };
    assert!(matches!(
        PlanComparePredStep::from(&pred),
        PlanComparePredStep::NotExists(_, _)
    ));
    let num = CompareExpr::Number(Integer::from(7_i64));
    assert!(matches!(
        PlanCompareExprStep::from(&num),
        PlanCompareExprStep::Leaf(CompareExpr::Number(_))
    ));
}
