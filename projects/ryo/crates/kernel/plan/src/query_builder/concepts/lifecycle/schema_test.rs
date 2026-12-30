//! Deep iterative `Clone` and `Drop` proofs for all 12 recursive `query_builder` types.

use crate::query_builder::types::{
    CompareBindingSpec, CompareDistinctSpec, ComparePredSpec, CompareValueExpr, ContextAxis,
    ContextEdge, EdgeSeal, ElementAnchor, FactExpr, FactSeries, FileAnchor, LineAnchor, LineEdge,
    LineEdgeAxis, NodeAnchor, OrderComparison, Shape, TokenAnchor,
};

#[test]
fn iterative_clone_and_drop_preserve_equality_across_all_recursive_types() {
    let mut node = NodeAnchor::kind("ident");
    for _ in 0_usize..64_usize {
        let mut parent = NodeAnchor::kind("binary_expr");
        parent.node_edges = vec![ContextEdge::direct(ContextAxis::Child, node)];
        node = parent;
    }
    let cloned_node = node.clone();
    assert_eq!(node, cloned_node);

    let mut tok = TokenAnchor::kind("comment");
    tok.token_edges = vec![ContextEdge::direct(
        ContextAxis::Parent,
        FileAnchor::whole(),
    )];
    let mut elem = ElementAnchor::kind("binary_expr");
    elem.element_edges = vec![ContextEdge::direct(ContextAxis::Child, tok)];
    let cloned_elem = elem.clone();
    assert_eq!(elem, cloned_elem);
    let shape = Shape::from(elem);
    assert_eq!(shape.clone(), shape);

    let mut line = LineAnchor::any();
    for _ in 0_usize..64_usize {
        let mut parent = LineAnchor::any();
        parent.edges = vec![LineEdge {
            axis: LineEdgeAxis::Next,
            seal: EdgeSeal::Exists,
            target: Box::new(line),
        }];
        line = parent;
    }
    let cloned_line = line.clone();
    assert_eq!(line, cloned_line);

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
