//! Pure `TryFrom` expansion of pattern disjunctions and `contains_self` into concrete shapes.
mod edges;
mod lifecycle;
mod self_match;
mod steps;

use self::steps::{ExpandAction, ExpanderStatus, PatternExpander, record_node_self_aliases};
use crate::pattern_plan::types::PatternFault;
use rustc_hash::FxHashSet;
use ryo_relations::description::types::KindBits;
use ryo_relations::description::types::KindVocabulary;
use ryo_ryoql::pattern::types::{
    EdgeKeySpec, ElementClass, NodeProperty, PatternDefinition, PatternPath, Quantifier,
    WrittenPattern, WrittenSpatialFilter,
};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;
use std::collections::BTreeMap;

/// Compile-time cap on DNF clause expansion to prevent exponential blowup.
pub(in crate::pattern_plan) const MAX_EXPANDED_BRANCHES: usize = 256;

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
#[derive(Clone, Debug, PartialEq, Eq)]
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

/// Map of `contains_self` self-match aliases (`alias -> canonical`) collected from one concrete tree.
pub(in crate::pattern_plan) struct SelfAliasMap(
    pub(in crate::pattern_plan) BTreeMap<WordText, WordText>,
);

impl From<&ExpandedPattern> for SelfAliasMap {
    fn from(root: &ExpandedPattern) -> Self {
        let mut map = BTreeMap::new();
        record_node_self_aliases(&mut map, root);
        if root.edges.is_empty() {
            return Self(map);
        }
        let mut stack: Vec<&ExpandedPattern> = root
            .edges
            .iter()
            .filter(|edge| edge.seal != Quantifier::Absent)
            .map(|edge| &edge.target)
            .collect();
        while let Some(node) = stack.pop() {
            record_node_self_aliases(&mut map, node);
            stack.extend(
                node.edges
                    .iter()
                    .filter(|edge| edge.seal != Quantifier::Absent)
                    .map(|edge| &edge.target),
            );
        }
        Self(map)
    }
}

/// DNF expansion of a `WrittenPattern` into one or more concrete `ExpandedPattern`s.
pub(in crate::pattern_plan) struct ExpandedShapes(pub(in crate::pattern_plan) Vec<ExpandedPattern>);

impl
    TryFrom<(
        &WrittenPattern,
        &[PatternDefinition],
        &KindVocabulary,
        Count,
        &mut FxHashSet<WordText>,
    )> for ExpandedShapes
{
    type Error = PatternFault;

    fn try_from(
        (root, patterns, vocabulary, node_count, active): (
            &WrittenPattern,
            &[PatternDefinition],
            &KindVocabulary,
            Count,
            &mut FxHashSet<WordText>,
        ),
    ) -> Result<Self, Self::Error> {
        let mut expander = PatternExpander::new(patterns, vocabulary, node_count, active);
        let mut action = ExpandAction::Start(root);
        loop {
            action = match action {
                ExpandAction::Start(pattern) => expander.start_pattern(pattern)?,
                ExpandAction::Completed(shapes) => {
                    if expander.status() == ExpanderStatus::Done {
                        return Ok(Self(shapes));
                    }
                    expander.deliver_completed(shapes)?
                }
                ExpandAction::Advance => expander.advance_edge_groups()?,
            };
        }
    }
}
