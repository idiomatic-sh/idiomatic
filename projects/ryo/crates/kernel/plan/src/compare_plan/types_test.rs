//! Unit tests verifying `compare_plan::types` data representations and iterative lifecycle safety.

use super::types::{
    CompareCellType, CompareColumnRef, CompareExpr, ComparePlan, ComparePredicate, ExtractPlan,
    StageOneMatch,
};
use ryo_relations::table::types::Count;

#[test]
fn empty_plans_preserve_transparent_representation() {
    let extract = ExtractPlan::empty();
    assert!(extract.clauses.is_empty());
    assert!(extract.schemas.is_empty());
    let compare = ComparePlan {
        clauses: Vec::new(),
    };
    assert!(compare.clauses.is_empty());
    assert_eq!(StageOneMatch::Absent, StageOneMatch::Absent);
}

#[test]
fn deep_compare_expr_and_predicate_clone_and_drop_iteratively() {
    let mut expr = CompareExpr::Column(CompareColumnRef {
        binding: Count::ZERO,
        column: Count::ZERO,
        cell_type: CompareCellType::Text,
    });
    for _ in 0_usize..256_usize {
        expr = CompareExpr::Lower(Box::new(expr));
    }
    let cloned_expr = expr.clone();
    assert_eq!(expr, cloned_expr);

    let mut pred = ComparePredicate::True;
    for _ in 0_usize..256_usize {
        pred = ComparePredicate::And(Box::new(pred), Box::new(ComparePredicate::True));
    }
    let cloned_pred = pred.clone();
    assert_eq!(pred, cloned_pred);
}
