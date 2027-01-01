//! Unit tests for iterative `Clone` and `Drop` of `CompareExpr` and `ComparePredicate`.

use crate::compare_plan::types::{
    CompareComparison, CompareDistinct, CompareExpr, ComparePredicate,
};
use crate::pattern_plan::types::Comparison;
use ryo_relations::cells::types::Integer;
use ryo_relations::description::types::WordText;
use ryo_relations::table::types::Count;

#[test]
fn iterative_clone_and_drop_handles_all_variants() {
    let expr = CompareExpr::Tuple(vec![
        CompareExpr::Add(
            Box::new(CompareExpr::Number(Integer::from(1_i64))),
            Box::new(CompareExpr::Subtract(
                Box::new(CompareExpr::CharLen(Box::new(CompareExpr::NaturalKey(
                    Box::new(CompareExpr::StripSuffix(
                        Box::new(CompareExpr::StripPrefix(
                            Box::new(CompareExpr::Capture(
                                Box::new(CompareExpr::Lower(Box::new(CompareExpr::Concat(
                                    Box::new(CompareExpr::Text(WordText::from("x"))),
                                    Box::new(CompareExpr::Text(WordText::from("y"))),
                                )))),
                                WordText::from("(x)"),
                            )),
                            WordText::from("p"),
                        )),
                        WordText::from("s"),
                    )),
                )))),
                Box::new(CompareExpr::Number(Integer::from(2_i64))),
            )),
        ),
        CompareExpr::TextSet(vec![WordText::from("a")]),
        CompareExpr::NumberSet(vec![Integer::from(3_i64)]),
        CompareExpr::TupleSet(vec![vec![WordText::from("u"), WordText::from("v")]]),
    ]);
    assert_eq!(expr.clone(), expr);

    let pred = ComparePredicate::Or(
        Box::new(ComparePredicate::NotExists {
            relation: WordText::from("r"),
            predicate: Box::new(ComparePredicate::Compare(CompareComparison {
                left_expr: CompareExpr::Number(Integer::from(1_i64)),
                operator: Comparison::Equal,
                right_expr: CompareExpr::Number(Integer::from(1_i64)),
            })),
        }),
        Box::new(ComparePredicate::And(
            Box::new(ComparePredicate::Exists {
                relation: WordText::from("r"),
                predicate: Box::new(ComparePredicate::Cyclic {
                    edge_relation: WordText::from("edges"),
                    src_column: Count::ZERO,
                    dst_column: Count(1_usize),
                    from_expr: CompareExpr::Text(WordText::from("a")),
                    to_expr: CompareExpr::Text(WordText::from("b")),
                }),
            }),
            Box::new(ComparePredicate::Count {
                relation: WordText::from("r"),
                distinct: CompareDistinct::AllRows,
                predicate: Box::new(ComparePredicate::True),
                comparison: Comparison::Greater,
                rhs: CompareExpr::Number(Integer::from(0_i64)),
            }),
        )),
    );
    assert_eq!(pred.clone(), pred);
}
