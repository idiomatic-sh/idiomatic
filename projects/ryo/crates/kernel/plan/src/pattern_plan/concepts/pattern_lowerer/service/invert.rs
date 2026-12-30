//! Sound `Up-Then-Fan-Out` root inversion for lowered `StructuralMatch` trees.

use super::invert_audit;
use super::invert_facts;
use crate::pattern_plan::concepts::lowerer_invert::types::{
    ChainSafety, InversionPlan, InvertNodeShape, InvertPresence, InvertRootStatus, InvertTreeFacts,
    InvertVocabIndex, NarrowFieldDepth, UpwardStepKind,
};
use crate::pattern_plan::types::{
    EdgeKey, EdgePath, MatchCondition, Navigation, Seal, StructuralMatch,
};
use ryo_relations::description::types::{KindVocabulary, MultiValuedFields};
use ryo_relations::table::types::Count;

/// Select a sound single-step `Parent` inversion candidate if profitable.
fn select_single_parent_step(root: &StructuralMatch, facts: &InvertTreeFacts) -> InversionPlan {
    let Some(root_facts) = facts.nodes.first().copied() else {
        return InversionPlan::None;
    };
    let range_sib_count = root
        .edges
        .iter()
        .filter(|edge| matches!(edge.navigation, Navigation::After | Navigation::Before))
        .count();
    if let Some(edge_idx) = root.edges.iter().enumerate().find_map(|(idx, edge)| {
        let ef = facts.edges.get(root_facts.edge_start.0 + idx)?;
        let tf = facts.nodes.get(ef.target_id.0)?;
        if ef.upward_kind != UpwardStepKind::Parent {
            return None;
        }
        let root_narrow = root_facts.narrow_leaf == InvertPresence::Yes;
        let target_direct_narrow = tf.narrow_single_field_depth != NarrowFieldDepth::None;
        let fan_out_ok = tf.has_fan_out == InvertPresence::Yes
            && (!root_narrow
                || (target_direct_narrow && tf.has_multi_fan_out == InvertPresence::Yes));
        let sib_ok =
            range_sib_count > 0 && !root_narrow && edge.target.kinds.len() <= root.kinds.len();
        if !(fan_out_ok || sib_ok) {
            return None;
        }
        let step = Count(idx);
        (invert_audit::validate_chain(root, [step].as_slice(), facts) == ChainSafety::Safe)
            .then_some(step)
    }) {
        return InversionPlan::SingleStep {
            edge_idx,
            axis: Navigation::Child,
        };
    }
    InversionPlan::None
}

/// Select a sound single-step `Ancestor` inversion candidate if profitable.
fn select_single_ancestor_step(root: &StructuralMatch, facts: &InvertTreeFacts) -> InversionPlan {
    let Some(root_facts) = facts.nodes.first().copied() else {
        return InversionPlan::None;
    };
    let root_desc_count = root
        .edges
        .iter()
        .enumerate()
        .filter(|&(idx, edge)| {
            edge.navigation == Navigation::Descendant
                || facts
                    .edges
                    .get(root_facts.edge_start.0 + idx)
                    .and_then(|ef| facts.nodes.get(ef.target_id.0))
                    .is_some_and(|cf| cf.has_descendant == InvertPresence::Yes)
        })
        .count();
    if let Some(edge_idx) = root.edges.iter().enumerate().find_map(|(idx, _)| {
        let ef = facts.edges.get(root_facts.edge_start.0 + idx)?;
        let tf = facts.nodes.get(ef.target_id.0)?;
        if ef.upward_kind != UpwardStepKind::Ancestor {
            return None;
        }
        let target_desc = usize::from(tf.has_descendant == InvertPresence::Yes);
        if root_desc_count > target_desc
            || tf.has_descendant == InvertPresence::Yes
            || tf.has_range_sibling == InvertPresence::Yes
            || root_facts.narrow_leaf == InvertPresence::Yes
            || tf.has_fan_out != InvertPresence::Yes
        {
            return None;
        }
        let step = Count(idx);
        (invert_audit::validate_chain(root, [step].as_slice(), facts) == ChainSafety::Safe)
            .then_some(step)
    }) {
        return InversionPlan::SingleStep {
            edge_idx,
            axis: Navigation::Descendant,
        };
    }
    InversionPlan::None
}

/// Select the highest-priority sound and profitable inversion plan for `root`.
pub(super) fn select_inversion_plan(
    root: &StructuralMatch,
    facts: &InvertTreeFacts,
    vocab: &InvertVocabIndex,
) -> InversionPlan {
    let candidates = invert_audit::collect_root_parent_candidates(root, facts, vocab);
    if let Some(slice) = candidates.ranges.iter().copied().find(|range| {
        candidates
            .steps
            .get(range.start.0..range.end.0)
            .is_some_and(|path| {
                invert_audit::validate_chain(root, path, facts) == ChainSafety::Safe
            })
    }) && let Some(chosen) = candidates.steps.get(slice.start.0..slice.end.0)
    {
        return InversionPlan::ParentChain(chosen.to_vec());
    }
    let parent_step = select_single_parent_step(root, facts);
    if !matches!(parent_step, InversionPlan::None) {
        return parent_step;
    }
    select_single_ancestor_step(root, facts)
}

/// Apply sound `Up-Then-Fan-Out` root inversion to `root` in place.
pub(super) fn invert_root(
    root: &mut StructuralMatch,
    conditions: &[MatchCondition],
    vocabulary: &KindVocabulary,
    node_count: Count,
    multi_valued_fields: MultiValuedFields,
) {
    if !root
        .edges
        .iter()
        .any(|edge| matches!(edge.navigation, Navigation::Parent | Navigation::Ancestor))
    {
        return;
    }
    if invert_facts::check_pure_node(root, node_count) != InvertNodeShape::PureNode {
        return;
    }
    let vocab = invert_facts::build_vocab_index(vocabulary, node_count);
    if invert_facts::check_grammar_root(root.kinds.as_slice(), &vocab)
        == InvertRootStatus::GrammarRoot
    {
        return;
    }
    let facts =
        invert_facts::build_tree_facts(root, conditions, node_count, &vocab, multi_valued_fields);
    match select_inversion_plan(root, &facts, &vocab) {
        InversionPlan::None => {}
        InversionPlan::ParentChain(steps) => {
            for edge_idx in steps {
                if edge_idx.0 >= root.edges.len() {
                    return;
                }
                let mut tail = root.edges.split_off(edge_idx.0);
                let mut iter = tail.drain(..);
                let Some(mut removed) = iter.next() else {
                    return;
                };
                root.edges.extend(iter);
                removed.navigation = Navigation::Child;
                removed.through = EdgePath::Direct;
                removed.seal = Seal::Exists;
                removed.key = EdgeKey::Unkeyed;
                std::mem::swap(root, &mut removed.target);
                root.edges.push(removed);
            }
        }
        InversionPlan::SingleStep { edge_idx, axis } => {
            if edge_idx.0 >= root.edges.len() {
                return;
            }
            let mut removed = root.edges.remove(edge_idx.0);
            removed.navigation = axis;
            removed.through = EdgePath::Direct;
            removed.seal = Seal::Exists;
            removed.key = EdgeKey::Unkeyed;
            std::mem::swap(root, &mut removed.target);
            root.edges.push(removed);
        }
    }
}
