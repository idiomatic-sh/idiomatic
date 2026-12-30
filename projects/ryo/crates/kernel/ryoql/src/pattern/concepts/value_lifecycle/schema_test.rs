//! Proof for iterative `Clone` and `Drop` of nested `WrittenValue` and `WrittenComparePredicate` trees.
use crate::pattern::types::{
    WrittenCompareBinding, WrittenComparePredicate, WrittenComparison, WrittenOptionalPredicate,
    WrittenValue,
};
use crate::query_tokens::types::WordText;
use ryo_relations::cells::types::Integer;

#[test]
fn iterative_clone_and_drop_preserve_nested_values_and_predicates() {
    let val = WrittenValue::Add(
        Box::new(WrittenValue::Call(
            WordText::from("len"),
            vec![WrittenValue::Tuple(vec![
                WrittenValue::Number(Integer::from(1_i64)),
                WrittenValue::Bytes(WordText::from("a")),
            ])],
        )),
        Box::new(WrittenValue::Subtract(
            Box::new(WrittenValue::Number(Integer::from(3_i64))),
            Box::new(WrittenValue::Number(Integer::from(2_i64))),
        )),
    );
    assert_eq!(val.clone(), val);

    let leaf = WrittenComparePredicate::Compare(WrittenComparison {
        left: val,
        operator: WordText::from("="),
        right: WrittenValue::Number(Integer::from(2_i64)),
    });
    let pred = WrittenComparePredicate::And(
        Box::new(WrittenComparePredicate::Exists {
            binding: WrittenCompareBinding {
                alias: WordText::from("a"),
                relation: WordText::from("rel"),
            },
            predicate: WrittenOptionalPredicate::Predicate(Box::new(leaf.clone())),
        }),
        Box::new(WrittenComparePredicate::Or(
            Box::new(leaf.clone()),
            Box::new(leaf),
        )),
    );
    assert_eq!(pred.clone(), pred);
}
