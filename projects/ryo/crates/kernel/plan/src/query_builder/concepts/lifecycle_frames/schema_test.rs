//! Unit proofs for `query_builder::concepts::lifecycle_frames::schema`.

use super::schema::{
    QbCmpExprStep, QbCmpPredStep, QbFactCloneStep, QbFactSeriesCloneStep, QbLineBuildFrame,
    QbShapeCloneStep,
};
use crate::query_builder::schema::LineEdgeAxis;
use crate::query_builder::schema::{AutoAnchor, ContextEdge, LineAnchor, LineEdge, Shape};
use crate::query_builder::schema::{
    CompareBindingSpec, CompareDistinctSpec, ComparePredSpec, CompareValueExpr,
};
use crate::query_builder::types::FactSeries;
use crate::query_builder::types::OrderComparison;
use crate::query_builder::types::{BranchCount, ContextAxis, FactExpr};

#[test]
fn frames_classify_shapes_facts_and_compare_nodes() {
    let mut line = LineAnchor::any();
    line.edges = vec![LineEdge {
        axis: LineEdgeAxis::Next,
        seal: BranchCount::Exists,
        target: Box::new(LineAnchor::any()),
    }];
    let line_frame = QbLineBuildFrame::from(&line);
    assert!(line_frame.shell.edges.is_empty());

    let mut root = AutoAnchor::kind("ident");
    root.auto_edges = vec![ContextEdge::direct(
        ContextAxis::Child,
        AutoAnchor::kind("ident"),
    )];
    let shape = Shape::from(root);
    assert!(matches!(
        QbShapeCloneStep::from(&shape),
        QbShapeCloneStep::Anchor(_, edges) if edges.len() == 1_usize
    ));

    let expr = FactExpr::Lower(Box::new(FactExpr::literal("abc")));
    assert!(matches!(
        QbFactCloneStep::from(&expr),
        QbFactCloneStep::Unary(_, _)
    ));
    let series = FactSeries::Value(Box::new(FactExpr::int(1_i64)));
    assert!(matches!(
        QbFactSeriesCloneStep::from(&series),
        QbFactSeriesCloneStep::Value(_)
    ));

    let cexpr = CompareValueExpr::Add(
        Box::new(CompareValueExpr::int(1_i64)),
        Box::new(CompareValueExpr::int(2_i64)),
    );
    assert!(matches!(
        QbCmpExprStep::from(&cexpr),
        QbCmpExprStep::Binary(_, _, _)
    ));

    let cpred = ComparePredSpec::count(
        CompareBindingSpec::bind("a", "defs"),
        CompareDistinctSpec::AllRows,
        ComparePredSpec::True,
        OrderComparison::Greater,
        CompareValueExpr::int(0_i64),
    );
    assert!(matches!(
        QbCmpPredStep::from(&cpred),
        QbCmpPredStep::Count(_, _)
    ));
}
