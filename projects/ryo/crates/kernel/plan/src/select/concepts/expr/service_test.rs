//! Unit tests for `ExprServicePort`, `Expr`, `WindowSeries`, `Cond`, `CondGroup`, `Flow`, and `FlowStep`.

use super::factory;
use super::interface::ExprServicePort;
use crate::query_builder::types::{
    FactComparison, FactExpr, FlowOccurrence, FlowSelection, PathQuery,
};
use crate::select::types::{
    Cond, Expr, Flow, FlowOp, FlowStep, NodeVar, Property, SyntaxFact, WindowSeries,
};
use instrumentation::Off;

/// Shared contract checker exercising `ExprServicePort::into_condition`.
fn check(svc: &impl ExprServicePort) {
    let a = NodeVar::of(1_usize);
    let b = NodeVar::of(2_usize);

    let text_expr = Expr::text_of(a)
        .strip_prefix("pre_")
        .strip_suffix("_suf")
        .lower()
        .natural_key()
        .concat(Expr::between(a, b));
    let cond = text_expr.starts_with(Expr::text("a"));
    let lowered = svc.into_condition(cond);
    assert_eq!(lowered.op, FactComparison::StartsWith);

    let num_expr = Expr::prop(a, Property::Line)
        .add(Expr::ancestor_count(a, ["block"]))
        .subtract(Expr::child_count(b, ["stmt"]))
        .add(Expr::leading_gap(a).char_len())
        .add(Expr::trailing_gap(b).count_matches("[a-z]"))
        .add(Expr::fact(a, SyntaxFact::StaticName).distinct_matches("[a-z]"))
        .first_in_file()
        .prev_in_file()
        .prior_count_in_file()
        .count_in_file();
    assert_eq!(
        svc.into_condition(num_expr.ge(Expr::num(0_i64))).op,
        FactComparison::AtLeast
    );

    let series = WindowSeries::start(a)
        .prior_max(WindowSeries::column(a, SyntaxFact::NumericValue))
        .difference(WindowSeries::value(Expr::num(1_i64)));
    assert!(matches!(
        Expr::maximum(series.clone()).inner,
        FactExpr::Maximum(_)
    ));
    assert!(matches!(
        Expr::distinct_count(series).inner,
        FactExpr::DistinctCount(_)
    ));

    let tuple_cond =
        Expr::tuple([Expr::text_of(a), Expr::text_of(b)]).not_in(Expr::tuple_set([["x", "y"]]));
    assert_eq!(svc.into_condition(tuple_cond).op, FactComparison::NotIn);

    let group = Cond::any_of([[
        Expr::text_of(a).matches("^a"),
        Expr::text_of(b).glob("*.txt"),
    ]])
    .or_branch([
        Expr::text_of(a).is_in(Expr::text_set(["k"])),
        Expr::text_of(a).not_starts_with(Expr::text("_")),
        Expr::text_of(a).not_ends_with(Expr::text("_")),
        Expr::text_of(b).not_glob("*.bak"),
    ]);
    assert_eq!(group.inner.branches.len(), 2_usize);
    assert_eq!(group.inner.branches[1].len(), 4_usize);

    let step = FlowStep::kinds(["bin_expr", "ident"])
        .at(0_usize)
        .with_op(0_usize, FlowOp::Equal);
    assert_eq!(step.inner.selector_mode, FlowSelection::At(0_usize.into()));
    assert_eq!(step.inner.selector_operators.len(), 1_usize);

    assert_eq!(Flow::void().inner, PathQuery::Void);
    assert!(matches!(
        Flow::before(["return_stmt"], "expr", "block").inner,
        PathQuery::Before { .. }
    ));
    assert!(matches!(
        Flow::missing([step.clone()]).inner,
        PathQuery::Count {
            test: FlowOccurrence::Missing,
            ..
        }
    ));
    assert!(matches!(
        Flow::repeated([step.clone()]).inner,
        PathQuery::Count {
            test: FlowOccurrence::Repeated,
            ..
        }
    ));
    assert!(matches!(
        Flow::present([step.clone()]).inner,
        PathQuery::Count {
            test: FlowOccurrence::Present,
            ..
        }
    ));
    assert!(matches!(
        Flow::absent([step]).inner,
        PathQuery::Count {
            test: FlowOccurrence::Absent,
            ..
        }
    ));
    assert!(matches!(
        Expr::flow(Flow::void()).inner,
        FactExpr::Path(PathQuery::Void)
    ));
}

#[test]
fn fluent_expr_cond_series_and_flow_builders_lower_cleanly() {
    let svc = factory::new(Off);
    check(&svc);
}
