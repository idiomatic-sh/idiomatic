//! Unit proofs for zero-allocation iterative `Drop` on deep `FactExpr`, `FactSeries`, `CompareValueExpr`, and `ComparePredSpec` trees.

use crate::query_builder::schema::{ComparePredSpec, CompareValueExpr};
use crate::query_builder::types::{FactExpr, FactSeries};

#[test]
fn drops_deep_nested_expressions_series_tuples_and_predicates_without_stack_overflow() {
    let mut fact = FactExpr::literal("leaf");
    for _ in 0_usize..2_000_usize {
        fact = FactExpr::Concat(
            Box::new(FactExpr::Tuple(vec![
                fact,
                FactExpr::Maximum(FactSeries::Difference(
                    Box::new(FactSeries::Value(Box::new(FactExpr::Lower(Box::new(
                        FactExpr::literal("x"),
                    ))))),
                    Box::new(FactSeries::Start("a".into())),
                )),
            ])),
            Box::new(FactExpr::int(1_i64)),
        );
    }
    drop(fact);

    let mut series = FactSeries::Start("a".into());
    for _ in 0_usize..2_000_usize {
        series = FactSeries::Difference(
            Box::new(series),
            Box::new(FactSeries::Value(Box::new(FactExpr::literal("s")))),
        );
    }
    drop(series);

    let mut cmp_val = CompareValueExpr::text("v");
    for _ in 0_usize..2_000_usize {
        cmp_val = CompareValueExpr::Concat(
            Box::new(CompareValueExpr::Tuple(vec![
                cmp_val,
                CompareValueExpr::Lower(Box::new(CompareValueExpr::text("w"))),
            ])),
            Box::new(CompareValueExpr::int(2_i64)),
        );
    }
    drop(cmp_val);

    let mut cmp_pred = ComparePredSpec::True;
    for _ in 0_usize..2_000_usize {
        cmp_pred = ComparePredSpec::And(Box::new(cmp_pred), Box::new(ComparePredSpec::True));
    }
    drop(cmp_pred);
}

#[test]
fn drops_deep_right_nested_tuples_in_linear_time_without_stack_overflow() {
    let mut fact = FactExpr::int(0_i64);
    for idx in 0_i64..5_000_i64 {
        fact = FactExpr::Tuple(vec![FactExpr::int(idx), fact]);
    }
    drop(fact);

    let mut cmp_val = CompareValueExpr::int(0_i64);
    for idx in 0_i64..5_000_i64 {
        cmp_val = CompareValueExpr::Tuple(vec![CompareValueExpr::int(idx), cmp_val]);
    }
    drop(cmp_val);
}
