//! Deep iterative `Clone` and `Drop` proofs for recursive expression and predicate types.

use crate::query_builder::schema::{
    CompareBindingSpec, CompareDistinctSpec, ComparePredSpec, CompareValueExpr,
};
use crate::query_builder::types::FactExpr;
use crate::query_builder::types::FactSeries;
use crate::query_builder::types::OrderComparison;

#[test]
fn iterative_clone_and_drop_preserve_equality_across_recursive_expressions() {
    let mut fexpr = FactExpr::int(1_i64);
    for _ in 0_usize..64_usize {
        fexpr = FactExpr::Add(Box::new(fexpr), Box::new(FactExpr::int(1_i64)));
    }
    let series = FactSeries::Difference(
        Box::new(FactSeries::Value(Box::new(fexpr))),
        Box::new(FactSeries::Start("x".into())),
    );
    let cloned_series = series.clone();
    assert_eq!(series, cloned_series);
    let wrapped = FactExpr::Maximum(series);
    assert_eq!(wrapped.clone(), wrapped);

    let mut mutual = FactSeries::Start("k".into());
    for _ in 0_usize..16_usize {
        let tuple_expr = FactExpr::Tuple(vec![
            FactExpr::DistinctCount(mutual),
            FactExpr::Lower(Box::new(FactExpr::literal("v"))),
        ]);
        mutual = FactSeries::PriorMax(
            Box::new(FactSeries::Value(Box::new(tuple_expr))),
            Box::new(FactSeries::Start("k".into())),
        );
    }
    assert_eq!(mutual.clone(), mutual);
    let mutual_expr = FactExpr::Maximum(mutual);
    assert_eq!(mutual_expr.clone(), mutual_expr);

    let mut cexpr = CompareValueExpr::text("a");
    for _ in 0_usize..64_usize {
        cexpr = CompareValueExpr::Lower(Box::new(cexpr));
    }
    assert_eq!(cexpr.clone(), cexpr);

    let mut cpred = ComparePredSpec::True;
    for _ in 0_usize..64_usize {
        cpred = ComparePredSpec::conjunction(
            cpred,
            ComparePredSpec::count(
                CompareBindingSpec::bind("a", "defs"),
                CompareDistinctSpec::AllRows,
                ComparePredSpec::True,
                OrderComparison::Greater,
                CompareValueExpr::int(0_i64),
            ),
        );
    }
    assert_eq!(cpred.clone(), cpred);
}
