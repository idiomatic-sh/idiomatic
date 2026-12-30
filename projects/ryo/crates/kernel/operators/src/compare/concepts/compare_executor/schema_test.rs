//! Unit test proving deeply nested `EvalValue::Tuple` drops iteratively without stack overflow.

use super::super::ir::schema::ScalarInt;
use super::schema::EvalValue;

#[test]
fn deep_eval_value_drops_iteratively() {
    let mut val = EvalValue::Num(ScalarInt(1_i64));
    for _ in 0_usize..400_usize {
        val = EvalValue::Tuple(vec![val]);
    }
    drop(val);
}
