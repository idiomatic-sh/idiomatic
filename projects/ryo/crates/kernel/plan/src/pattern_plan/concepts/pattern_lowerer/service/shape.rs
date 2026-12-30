//! Iterative per-node shape lowering and concrete clause binding.

use super::super::types::{
    FinishEdgeCtx, NextResolveChild, PendingEdgeSlot, Resolution, ResolveFrame,
};
use super::conditions;
use super::conditions_leaf;
use super::expand;
use super::guards;
use super::invert;
use super::keys;
use super::resolve;
use super::scalar_domain;
use super::scans;
use super::shape_step;
use crate::pattern_lower::types::{BoundClause, ConditionEnv, RuleDefs};
use crate::pattern_plan::concepts::expanded_shape::schema::ExpandedPattern;
use crate::pattern_plan::concepts::lowerer_keys::types::{EnclosingSeal, KeyInferTarget};
use crate::pattern_plan::types::{
    MatchClause, MatchCondition, MatchElement, OrBranches, PatternFault, PolicyScope,
    StructuralMatch,
};
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use ryo_relations::description::types::{KindVocabulary, MultiValuedFields};
use ryo_relations::table::types::Count;
use ryo_ryoql::pattern::types::{CaptureName, WrittenClause, WrittenSuppression};
use ryo_ryoql::query_tokens::types::WordText;
use std::collections::BTreeMap;
use std::ops::ControlFlow;

/// Iteratively lower an `ExpandedPattern` into a vocabulary-bound `StructuralMatch` tree.
pub(super) fn resolve_structural_tree<'a>(
    scope: &mut Resolution<'a>,
    tree: &'a ExpandedPattern,
) -> Result<StructuralMatch, PatternFault> {
    let root_shape = shape_step::init_expanded_shape(scope, tree)?;
    let mut stack = vec![ResolveFrame {
        shape: root_shape,
        edges: tree.edges.as_slice(),
        next_edge: Count::ZERO,
        pending: PendingEdgeSlot::Empty,
    }];
    loop {
        let next_child = {
            let Some(frame) = stack.last_mut() else {
                return Err(PatternFault::Element);
            };
            if let Some(edge) = frame.edges.get(frame.next_edge.0) {
                frame.next_edge.0 += 1;
                let meta = shape_step::prepare_edge_meta(scope, frame.shape.element, edge)?;
                frame.pending = PendingEdgeSlot::Waiting(meta);
                NextResolveChild::Descend(&edge.target)
            } else {
                NextResolveChild::FinishFrame
            }
        };
        if let NextResolveChild::Descend(target_tree) = next_child {
            let child_shape = shape_step::init_expanded_shape(scope, target_tree)?;
            stack.push(ResolveFrame {
                shape: child_shape,
                edges: target_tree.edges.as_slice(),
                next_edge: Count::ZERO,
                pending: PendingEdgeSlot::Empty,
            });
            continue;
        }
        let Some(mut finished) = stack.pop() else {
            return Err(PatternFault::Element);
        };
        shape_step::specialize_op_tags(scope.vocabulary, &mut finished.shape)?;
        let Some(parent) = stack.last_mut() else {
            return Ok(finished.shape);
        };
        let PendingEdgeSlot::Waiting(meta) =
            std::mem::replace(&mut parent.pending, PendingEdgeSlot::Empty)
        else {
            return Err(PatternFault::Element);
        };
        let mut finish_ctx = FinishEdgeCtx {
            scope,
            parent: &mut parent.shape,
        };
        let resolved = shape_step::finish_resolved_edge(&mut finish_ctx, meta, finished.shape)?;
        parent.shape.edges.push(resolved);
    }
}

/// Validate all scalar `or` groups and bounded regex guards for a lowered clause.
fn check_clause_guards(
    root: &StructuralMatch,
    conditions: &[MatchCondition],
    or_groups: &[OrBranches],
) -> Result<(), PatternFault> {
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

/// Resolve the suppression owner scope, allocating a capture slot if bound by name.
pub(super) fn resolve_suppression_owner(
    suppression: &WrittenSuppression,
    names: &mut Vec<WordText>,
    aliases: &BTreeMap<WordText, WordText>,
) -> PolicyScope {
    match suppression {
        WrittenSuppression::Call(call) => match &call.owner {
            CaptureName::Anonymous => PolicyScope::Finding,
            CaptureName::Named(name) => {
                PolicyScope::Binding(conditions_leaf::assign_slot(names, aliases, name))
            }
        },
        WrittenSuppression::Unconditional
        | WrittenSuppression::Comments { .. }
        | WrittenSuppression::AuditComments { .. } => PolicyScope::Finding,
    }
}

/// Return the first pre-allocated capture slot name missing from `bound`, if any.
fn find_missing_binding<'a>(
    names: &'a [WordText],
    bound: &FxHashSet<&WordText>,
) -> ControlFlow<&'a WordText> {
    for name in names {
        if !bound.contains(name) {
            return ControlFlow::Break(name);
        }
    }
    ControlFlow::Continue(())
}

/// Bind one concrete non-disjunctive expanded clause to dense capture slots and provider coordinates.
fn bind_expanded_clause(
    defs: RuleDefs<'_>,
    clause: &WrittenClause,
    extra_slots: &[WordText],
    expanded_root: &ExpandedPattern,
    vocabulary: &KindVocabulary,
    node_count: Count,
    multi_valued_fields: MultiValuedFields,
) -> Result<BoundClause, PatternFault> {
    let aliases = expand::collect_self_aliases(expanded_root);
    let primary_emit = match aliases.get(&clause.emit) {
        Some(target) => target.clone(),
        None => clause.emit.clone(),
    };
    let mut names = vec![primary_emit];
    for extra in extra_slots {
        conditions_leaf::record_slot(&mut names, &aliases, extra);
    }
    let extent = resolve::resolve_extent(&clause.extent, &mut names, &aliases);
    let mut cond_env = ConditionEnv {
        names: &mut names,
        aliases: &aliases,
        consts: defs.consts,
        vocabulary,
        node_count,
    };
    let lowered_conditions = clause
        .conditions
        .iter()
        .map(|test| conditions::bind_condition(test, &mut cond_env))
        .collect::<Result<Vec<_>, _>>()?;
    let or_groups = conditions::bind_or_groups(clause.or_groups.as_slice(), &mut cond_env)?;
    let owner = resolve_suppression_owner(&clause.suppression, &mut names, &aliases);
    resolve::collect_join_slots(expanded_root, &mut names, &aliases);
    let initial_name_count = names.len();
    let name_index: FxHashMap<WordText, Count> = names
        .iter()
        .enumerate()
        .map(|(index, name)| (name.clone(), Count(index)))
        .collect();
    let mut scope = Resolution {
        names,
        name_index,
        aliases: &aliases,
        defs,
        vocabulary,
        node_count,
        bound: FxHashSet::with_hasher(FxBuildHasher),
        visible: FxHashSet::with_hasher(FxBuildHasher),
        visible_undo: Vec::new(),
    };
    let mut root = resolve_structural_tree(&mut scope, expanded_root)?;
    if matches!(root.element, MatchElement::Node | MatchElement::Element) && root.kinds.is_empty() {
        return Err(PatternFault::Element);
    }
    if let Some(preallocated) = scope.names.get(..initial_name_count)
        && let ControlFlow::Break(missing) = find_missing_binding(preallocated, &scope.bound)
    {
        return Err(PatternFault::Binding(missing.clone()));
    }
    invert::invert_root(
        &mut root,
        lowered_conditions.as_slice(),
        vocabulary,
        node_count,
        multi_valued_fields,
    );
    let mut key_target = KeyInferTarget {
        shape: &mut root,
        names: &mut scope.names,
    };
    let metrics = keys::infer_keys_with_metrics(
        &mut key_target,
        lowered_conditions.as_slice(),
        EnclosingSeal::ExistsOnly,
        multi_valued_fields,
    );
    debug_assert!(
        metrics.shape_visits.0 >= 1_usize,
        "edge key inference visits at least the root shape"
    );
    check_clause_guards(&root, lowered_conditions.as_slice(), or_groups.as_slice())?;
    let suppression = scalar_domain::bind_suppression(&clause.suppression, owner)?;
    Ok(BoundClause {
        matcher: MatchClause {
            root,
            extent,
            conditions: lowered_conditions,
            or_groups,
            suppression,
        },
        names: scope.names,
        aliases,
    })
}

/// Optimize (`specialize_op_tags`, `invert_root`, `infer_keys_with_metrics`) and validate
/// (`check_clause_guards`, `check_clause_scans`) a pre-bound `MatchClause`.
pub(super) fn finalize_clause(
    mut clause: MatchClause,
    mut names: Vec<WordText>,
    vocabulary: &KindVocabulary,
    node_count: Count,
    multi_valued_fields: MultiValuedFields,
) -> Result<MatchClause, PatternFault> {
    let mut stack = vec![&mut clause.root];
    while let Some(shape) = stack.pop() {
        shape_step::specialize_op_tags(vocabulary, shape)?;
        stack.extend(shape.edges.iter_mut().rev().map(|edge| &mut edge.target));
    }
    if matches!(
        clause.root.element,
        MatchElement::Node | MatchElement::Element
    ) && clause.root.kinds.is_empty()
    {
        return Err(PatternFault::Element);
    }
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

/// Expand and bind one `WrittenClause` with optional extra extraction slots.
pub(super) fn bind_clause_set(
    defs: RuleDefs<'_>,
    clause: &WrittenClause,
    extra_slots: &[WordText],
    vocabulary: &KindVocabulary,
    node_count: Count,
    multi_valued_fields: MultiValuedFields,
) -> Result<Vec<BoundClause>, PatternFault> {
    let mut active = FxHashSet::with_hasher(FxBuildHasher);
    let expanded_roots = expand::expand_shapes(
        &clause.root,
        defs.patterns,
        vocabulary,
        node_count,
        &mut active,
    )?;
    expanded_roots
        .iter()
        .map(|expanded_root| {
            bind_expanded_clause(
                defs,
                clause,
                extra_slots,
                expanded_root,
                vocabulary,
                node_count,
                multi_valued_fields,
            )
        })
        .collect()
}
