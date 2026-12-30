//! Unit tests verifying `compare_plan::types` data representations and iterative lifecycle safety.

use super::types::{
    CompareCellType, CompareColumnRef, CompareExpr, ComparePlan, ComparePredicate, ExtractPlan,
    ParamValue, ParameterBindings, StageOneMatch,
};
use ryo_relations::cells::types::Integer;
use ryo_relations::table::types::Count;
use ryo_ryoql::query_tokens::types::WordText;
use std::collections::BTreeMap;

#[test]
fn empty_plans_and_bindings_preserve_transparent_representation() {
    let bindings = ParameterBindings::empty();
    assert!(bindings.0.is_empty());
    let extract = ExtractPlan::empty();
    assert!(extract.clauses.is_empty());
    assert!(extract.schemas.is_empty());
    let compare = ComparePlan {
        clauses: Vec::new(),
    };
    assert!(compare.clauses.is_empty());
    assert_eq!(StageOneMatch::Absent, StageOneMatch::Absent);

    let mut map = BTreeMap::new();
    drop(map.insert(
        WordText::from("k"),
        ParamValue::Number(Integer::from(7_i64)),
    ));
    assert_eq!(ParameterBindings(map).0.len(), 1_usize);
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
