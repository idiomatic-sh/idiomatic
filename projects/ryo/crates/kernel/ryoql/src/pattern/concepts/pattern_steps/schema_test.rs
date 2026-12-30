//! Proof for single-node zipper transitions in `pattern_steps`.
use super::schema::{PatternAdvance, PatternShell, PatternStart};
use crate::pattern::types::{
    CaptureName, ElementClass, PatternHead, WrittenPattern, WrittenSpatialFilter,
};
use crate::query_tokens::types::WordText;

#[test]
fn shell_and_empty_advance_finish_without_descent() {
    let leaf = WrittenPattern {
        bind: CaptureName::Anonymous,
        head: PatternHead::Kinds(vec![WordText::from("leaf")]),
        class: ElementClass::Node,
        spatial: WrittenSpatialFilter::Any,
        properties: Vec::new(),
        edges: Vec::new(),
        edge_alternatives: Vec::new(),
    };
    let step = PatternAdvance::from(PatternStart {
        node: PatternShell::from(&leaf).0,
        rest_edges: leaf.edges.iter(),
        rest_alts: leaf.edge_alternatives.iter(),
    });
    assert!(matches!(step, PatternAdvance::AdvanceAlts(_)));
}
