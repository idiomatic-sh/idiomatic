//! Unit tests proving iterative stack-safe `Clone`/`Drop` and `Borrow` conversions for Stage-2 IR.

use super::super::ir::schema::{
    CompiledCompareExpr, CompiledComparePred, EncodedTuple, RelationName, ScalarInt, TextAtom,
    TextKey,
};
use std::borrow::Borrow;
use std::sync::Arc;

#[test]
fn deep_expr_clone_and_drop_are_stack_safe() {
    let mut expr = CompiledCompareExpr::Text(TextAtom(Arc::from("seed")));
    for idx in 0_i64..400_i64 {
        expr = CompiledCompareExpr::Add(
            Box::new(CompiledCompareExpr::Number(ScalarInt(idx))),
            Box::new(expr),
        );
    }
    let cloned = expr.clone();
    assert!(matches!(cloned, CompiledCompareExpr::Add(..)));
    drop(expr);
    drop(cloned);
}

#[test]
fn deep_pred_clone_and_drop_are_stack_safe() {
    let mut pred = CompiledComparePred::True;
    for _ in 0_usize..400_usize {
        pred = CompiledComparePred::And(Box::new(pred), Box::new(CompiledComparePred::True));
    }
    let cloned = pred.clone();
    assert!(matches!(cloned, CompiledComparePred::And(..)));
    drop(pred);
    drop(cloned);
}

#[test]
fn transparent_keys_borrow_raw_slices() {
    let rel = RelationName(Box::from("items"));
    let text = TextKey(Box::from("alpha"));
    let tuple = EncodedTuple(Box::from(&[1_u8, 2_u8][..]));
    let rel_str: &str = rel.borrow();
    let text_str: &str = text.borrow();
    let tuple_bytes: &[u8] = tuple.borrow();
    assert_eq!(rel_str, "items");
    assert_eq!(text_str, "alpha");
    assert_eq!(tuple_bytes, &[1_u8, 2_u8]);
}
