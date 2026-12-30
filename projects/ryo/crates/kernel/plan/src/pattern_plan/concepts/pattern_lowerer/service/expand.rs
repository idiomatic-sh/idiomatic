//! Iterative DNF expansion of pattern disjunctions and `contains_self` into concrete shapes.

use super::super::types::{ExpandAction, ExpandState};
use super::expand_self;
use super::expand_steps;
use crate::pattern_plan::concepts::expanded_shape::schema::ExpandedPattern;
use crate::pattern_plan::types::PatternFault;
use rustc_hash::FxHashSet;
use ryo_relations::description::types::KindVocabulary;
use ryo_relations::table::types::Count;
use ryo_ryoql::pattern::types::{PatternDefinition, Quantifier, WrittenPattern};
use ryo_ryoql::query_tokens::types::WordText;
use std::collections::BTreeMap;

/// Collect `contains_self` self-match aliases (`alias -> canonical`) from one concrete expanded tree.
pub(super) fn collect_self_aliases(root: &ExpandedPattern) -> BTreeMap<WordText, WordText> {
    let mut map = BTreeMap::new();
    let mut stack = Vec::with_capacity(8_usize);
    stack.push(root);
    while let Some(node) = stack.pop() {
        expand_self::record_self_aliases(&mut map, node);
        stack.extend(
            node.edges
                .iter()
                .filter(|edge| edge.seal != Quantifier::Absent)
                .map(|edge| &edge.target),
        );
    }
    map
}

/// Expand a `WrittenPattern` into one or more concrete non-disjunctive `ExpandedPattern`s.
pub(super) fn expand_shapes(
    root: &WrittenPattern,
    patterns: &[PatternDefinition],
    vocabulary: &KindVocabulary,
    node_count: Count,
    active: &mut FxHashSet<WordText>,
) -> Result<Vec<ExpandedPattern>, PatternFault> {
    let mut state = ExpandState {
        active,
        stack: Vec::new(),
    };
    let mut action = ExpandAction::Start(root);
    loop {
        action = match action {
            ExpandAction::Start(pattern) => {
                expand_steps::start_expand_step(pattern, patterns, &mut state)?
            }
            ExpandAction::Completed(shapes) => {
                if state.stack.is_empty() {
                    return Ok(shapes);
                }
                expand_steps::deliver_expand_step(shapes, vocabulary, node_count, &mut state)?
            }
            ExpandAction::Advance => expand_steps::advance_expand_step(&mut state.stack)?,
        };
    }
}
