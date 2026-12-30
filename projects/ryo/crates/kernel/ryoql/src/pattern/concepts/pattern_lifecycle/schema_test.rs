//! Proof for iterative `Clone` and `Drop` of nested `WrittenPattern` trees.
use crate::pattern::types::{
    CaptureName, EdgeKeySpec, ElementClass, PatternAxis, PatternEdge, PatternHead, PatternPath,
    Quantifier, WrittenPattern, WrittenSpatialFilter,
};
use crate::query_tokens::types::WordText;

#[test]
fn iterative_clone_and_drop_preserve_nested_pattern_and_alternatives() {
    let leaf = WrittenPattern {
        bind: CaptureName::Anonymous,
        head: PatternHead::Kinds(vec![WordText::from("leaf")]),
        class: ElementClass::Node,
        spatial: WrittenSpatialFilter::Any,
        properties: Vec::new(),
        edges: Vec::new(),
        edge_alternatives: Vec::new(),
    };
    let root = WrittenPattern {
        bind: CaptureName::Named(WordText::from("r")),
        head: PatternHead::Kinds(vec![WordText::from("root")]),
        class: ElementClass::Node,
        spatial: WrittenSpatialFilter::Any,
        properties: Vec::new(),
        edges: vec![PatternEdge {
            axis: PatternAxis::Contains,
            through: PatternPath::Direct,
            seal: Quantifier::Exists,
            key: EdgeKeySpec::Unkeyed,
            target: leaf.clone(),
        }],
        edge_alternatives: vec![
            Vec::new(),
            vec![PatternEdge {
                axis: PatternAxis::Has,
                through: PatternPath::Direct,
                seal: Quantifier::Exists,
                key: EdgeKeySpec::Unkeyed,
                target: leaf,
            }],
        ],
    };
    let cloned = root.clone();
    assert_eq!(cloned, root);
    let edge_clone = cloned.edges[0].clone();
    assert_eq!(edge_clone, root.edges[0]);
}
