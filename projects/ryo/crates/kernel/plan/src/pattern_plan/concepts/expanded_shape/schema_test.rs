//! Unit proofs for `ExpandedPattern` clone frames and iterative `Clone`/`Drop`.

use super::schema::{
    ExpandedAxis, ExpandedBuildFrame, ExpandedEdge, ExpandedHead, ExpandedPattern,
};
use ryo_ryoql::pattern::types::{
    EdgeKeySpec, ElementClass, PatternPath, Quantifier, WrittenSpatialFilter,
};
use ryo_ryoql::query_tokens::types::WordText;

#[test]
fn builds_expanded_frame_and_clones_nested_expanded_shapes() {
    let mut pat = ExpandedPattern {
        binds: vec![WordText::from("x")],
        self_aliases: Vec::new(),
        head: ExpandedHead::Kinds(vec![WordText::from("node")]),
        class: ElementClass::Node,
        spatial: WrittenSpatialFilter::Any,
        properties: Vec::new(),
        edges: Vec::new(),
    };
    for _ in 0..32 {
        pat = ExpandedPattern {
            binds: Vec::new(),
            self_aliases: Vec::new(),
            head: ExpandedHead::Kinds(vec![WordText::from("node")]),
            class: ElementClass::Node,
            spatial: WrittenSpatialFilter::Any,
            properties: Vec::new(),
            edges: vec![ExpandedEdge {
                axis: ExpandedAxis::Has,
                through: PatternPath::Direct,
                seal: Quantifier::Exists,
                key: EdgeKeySpec::Unkeyed,
                target: pat,
            }],
        };
    }
    let frame = ExpandedBuildFrame::from(&pat);
    assert_eq!(frame.edge_headers.len(), 1);
    assert_eq!(pat.clone(), pat);
}
