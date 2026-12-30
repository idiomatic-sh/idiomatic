//! Proof for single-node zipper transitions in `value_steps`.
use super::schema::{EmptyPredLeaf, PredEnter, ValueEnter};
use crate::pattern::types::WrittenValue;
use ryo_relations::cells::types::Integer;

#[test]
fn leaf_value_and_empty_predicate_enter_directly() {
    let val = WrittenValue::Number(Integer::from(7_i64));
    assert!(matches!(ValueEnter::from(&val), ValueEnter::Done(_)));
    let pred = EmptyPredLeaf::from(Integer::from(0_i64)).0;
    assert!(matches!(PredEnter::from(&pred), PredEnter::Done(_)));
}
