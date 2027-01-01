//! Structural clause finalization: op-tag specialization, root inversion, key inference, and validation.

use super::guards;
use super::invert;
use super::keys;
use super::op_tags;
use super::promote;
use super::scans;
use crate::pattern_plan::concepts::lowerer_keys::types::{EnclosingSeal, KeyInferTarget};
use crate::pattern_plan::types::{
    MatchClause, MatchCondition, MatchElement, OrBranches, PatternFault, StructuralMatch,
};
use ryo_relations::description::types::{KindVocabulary, MultiValuedFields, WordText};
use ryo_relations::table::types::Count;

/// Validate all scalar `or` groups and bounded regex guards for a lowered clause.
fn check_clause_guards(
    root: &StructuralMatch,
    conditions: &[MatchCondition],
    or_groups: &[OrBranches],
) -> Result<(), PatternFault> {
    if conditions.is_empty() && or_groups.is_empty() {
        return Ok(());
    }
    for group in or_groups {
        guards::check_or_group(group)?;
    }
    let slot_elements = guards::index_slot_elements(root);
    let all_guards = conditions.iter().chain(
        or_groups
            .iter()
            .flat_map(|group| group.0.iter().flat_map(|branch| branch.iter())),
    );
    for guard in all_guards {
        guards::check_regex_guard(&slot_elements, guard)?;
    }
    Ok(())
}

/// Optimize (`specialize_op_tags`, `promote_exists_predicates_and_demote_dead_operands`,
/// `invert_root`, `infer_keys_with_metrics`) and validate (`check_clause_guards`, `check_clause_scans`)
/// a pre-bound `MatchClause` while preserving any caller-pinned slots (e.g. Stage-1 extract columns).
pub(super) fn finalize_clause_with_pinned(
    mut clause: MatchClause,
    mut names: Vec<WordText>,
    vocabulary: &KindVocabulary,
    node_count: Count,
    multi_valued_fields: MultiValuedFields,
    pinned_slots: &[Count],
) -> Result<MatchClause, PatternFault> {
    let op_nav = op_tags::find_op_navigation(vocabulary)?;
    let mut stack = vec![&mut clause.root];
    while let Some(shape) = stack.pop() {
        op_tags::specialize_op_tags(op_nav, shape)?;
        stack.extend(shape.edges.iter_mut().rev().map(|edge| &mut edge.target));
    }
    if matches!(
        clause.root.element,
        MatchElement::Node | MatchElement::Element
    ) && clause.root.kinds.is_empty()
    {
        return Err(PatternFault::Element);
    }
    promote::promote_exists_predicates_and_demote_dead_operands(&mut clause, pinned_slots);
    invert::invert_root(
        &mut clause.root,
        clause.conditions.as_slice(),
        vocabulary,
        node_count,
        multi_valued_fields,
    );
    let mut key_target = KeyInferTarget {
        shape: &mut clause.root,
        names: &mut names,
    };
    let metrics = keys::infer_keys_with_metrics(
        &mut key_target,
        clause.conditions.as_slice(),
        EnclosingSeal::ExistsOnly,
        multi_valued_fields,
    );
    debug_assert!(
        metrics.shape_visits.0 >= 1_usize,
        "edge key inference visits at least the root shape"
    );
    check_clause_guards(
        &clause.root,
        clause.conditions.as_slice(),
        clause.or_groups.as_slice(),
    )?;
    scans::check_clause_scans(&clause, vocabulary, multi_valued_fields)?;
    Ok(clause)
}

/// Optimize (`specialize_op_tags`, `promote_exists_predicates_and_demote_dead_operands`,
/// `invert_root`, `infer_keys_with_metrics`) and validate (`check_clause_guards`, `check_clause_scans`)
/// a pre-bound `MatchClause`.
pub(super) fn finalize_clause(
    clause: MatchClause,
    names: Vec<WordText>,
    vocabulary: &KindVocabulary,
    node_count: Count,
    multi_valued_fields: MultiValuedFields,
) -> Result<MatchClause, PatternFault> {
    finalize_clause_with_pinned(
        clause,
        names,
        vocabulary,
        node_count,
        multi_valued_fields,
        &[],
    )
}
