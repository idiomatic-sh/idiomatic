//! Concrete expanded pattern shapes and single-step clone frames.

use ryo_relations::description::types::KindBits;
use ryo_ryoql::pattern::types::{
    EdgeKeySpec, ElementClass, NodeProperty, PatternPath, Quantifier, WrittenSpatialFilter,
};
use ryo_ryoql::query_tokens::types::WordText;

/// Concrete navigation axis with `contains_self` structurally eliminated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::pattern_plan) enum ExpandedAxis {
    /// Named direct child.
    Field(WordText),
    /// Any direct child.
    Has,
    /// Proper descendant.
    Contains,
    /// Nearest matching ancestor.
    Nearest,
    /// Immediate enclosing node.
    Parent,
    /// Any enclosing production.
    Ancestor,
    /// The current element follows a witness.
    After,
    /// The current element precedes a witness.
    Before,
    /// Immediately preceding sibling.
    Prev,
    /// Immediately preceding non-trivia sibling.
    Prior,
    /// Earlier trivia belonging to this significant sibling.
    Leading,
    /// Immediately following sibling.
    Next,
    /// Primary lexical declaration production bound to the current node.
    Declaration,
    /// Nearest enclosing-scope binding shadowed by the current node's lexical binding.
    Shadowed,
}

/// Concrete kind selector with `@pattern` references structurally eliminated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::pattern_plan) enum ExpandedHead {
    /// Direct list of grammar alternatives (or wildcard `_`).
    Kinds(Vec<WordText>),
    /// All kinds of the selected class except these.
    Except(Vec<WordText>),
    /// Pre-intersected non-empty vocabulary kind codes.
    Resolved(Vec<KindBits>),
}

/// Concrete edge after expanding disjunctions and `contains_self`.
#[derive(Debug, PartialEq, Eq)]
pub(in crate::pattern_plan) struct ExpandedEdge {
    /// Concrete navigation axis.
    pub(in crate::pattern_plan) axis: ExpandedAxis,
    /// Wrapper or stop-kind path.
    pub(in crate::pattern_plan) through: PatternPath,
    /// Edge quantifier.
    pub(in crate::pattern_plan) seal: Quantifier,
    /// Optional sibling key.
    pub(in crate::pattern_plan) key: EdgeKeySpec,
    /// Concrete target shape.
    pub(in crate::pattern_plan) target: ExpandedPattern,
}

/// Single non-disjunctive concrete pattern ready for vocabulary lowering.
#[derive(Debug, PartialEq, Eq)]
pub(in crate::pattern_plan) struct ExpandedPattern {
    /// Explicit capture names attached directly to this node (including `@pattern` binds).
    pub(in crate::pattern_plan) binds: Vec<WordText>,
    /// Capture names aliased to this node by a `contains_self` self-match.
    pub(in crate::pattern_plan) self_aliases: Vec<WordText>,
    /// Concrete head kind selector.
    pub(in crate::pattern_plan) head: ExpandedHead,
    /// Element class.
    pub(in crate::pattern_plan) class: ElementClass,
    /// Optional spatial containment filter on a `line` root.
    pub(in crate::pattern_plan) spatial: WrittenSpatialFilter,
    /// Node-local properties.
    pub(in crate::pattern_plan) properties: Vec<NodeProperty>,
    /// Nested concrete edges.
    pub(in crate::pattern_plan) edges: Vec<ExpandedEdge>,
}

/// Non-recursive metadata of one `ExpandedEdge` preserved across iterative cloning.
pub(in crate::pattern_plan) struct ExpandedEdgeHeader {
    /// Concrete navigation axis.
    pub(in crate::pattern_plan) axis: ExpandedAxis,
    /// Wrapper or stop-kind path.
    pub(in crate::pattern_plan) through: PatternPath,
    /// Edge quantifier.
    pub(in crate::pattern_plan) seal: Quantifier,
    /// Optional sibling key.
    pub(in crate::pattern_plan) key: EdgeKeySpec,
}

/// Deferred assembly frame for iterative `ExpandedPattern::clone`.
pub(in crate::pattern_plan) struct ExpandedBuildFrame {
    /// Cloned non-recursive shell of the `ExpandedPattern`.
    pub(in crate::pattern_plan) shell: ExpandedPattern,
    /// Cloned non-recursive edge headers.
    pub(in crate::pattern_plan) edge_headers: Vec<ExpandedEdgeHeader>,
}

impl From<&ExpandedPattern> for ExpandedBuildFrame {
    fn from(pat: &ExpandedPattern) -> Self {
        let edge_headers = pat
            .edges
            .iter()
            .map(|edge| ExpandedEdgeHeader {
                axis: edge.axis.clone(),
                through: edge.through.clone(),
                seal: edge.seal,
                key: edge.key.clone(),
            })
            .collect();
        Self {
            shell: ExpandedPattern {
                binds: Vec::from(pat.binds.as_slice()),
                self_aliases: Vec::from(pat.self_aliases.as_slice()),
                head: pat.head.clone(),
                class: pat.class,
                spatial: pat.spatial.clone(),
                properties: Vec::from(pat.properties.as_slice()),
                edges: Vec::with_capacity(pat.edges.len()),
            },
            edge_headers,
        }
    }
}
