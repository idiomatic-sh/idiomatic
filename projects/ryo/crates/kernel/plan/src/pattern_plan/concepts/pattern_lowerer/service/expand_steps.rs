//! Single-step stack-machine transitions for iterative `WrittenPattern` DNF expansion.

use super::super::constants::MAX_EXPANDED_BRANCHES;
use super::super::types::{ExpandAction, ExpandFrame, ExpandState};
use super::expand_edges;
use super::expand_self;
use crate::pattern_plan::concepts::expanded_shape::schema::{ExpandedHead, ExpandedPattern};
use crate::pattern_plan::types::PatternFault;
use ryo_relations::description::types::KindVocabulary;
use ryo_relations::table::types::Count;
use ryo_ryoql::pattern::types::{CaptureName, PatternDefinition, PatternHead, WrittenPattern};
use std::ops::ControlFlow;

/// Push an `EdgeGroups` frame onto `stack` when `tree` has edges, or return `bases` immediately.
pub(super) fn push_edge_groups<'a>(
    stack: &mut Vec<ExpandFrame<'a>>,
    tree: &'a WrittenPattern,
    bases: Vec<ExpandedPattern>,
) -> ExpandAction<'a> {
    if tree.edges.is_empty() && tree.edge_alternatives.is_empty() {
        return ExpandAction::Completed(bases);
    }
    let (acc, saved_bases) = if tree.edge_alternatives.is_empty() {
        (bases, Vec::new())
    } else {
        (Vec::from(bases.as_slice()), bases)
    };
    if stack.is_empty() {
        stack.reserve(4_usize);
    }
    stack.push(ExpandFrame::EdgeGroups {
        tree,
        bases: saved_bases,
        group_idx: Count::ZERO,
        edge_idx: Count::ZERO,
        acc,
        out: Vec::new(),
        pending_edge: ControlFlow::Continue(()),
    });
    ExpandAction::Advance
}

/// Start expanding one `WrittenPattern` node.
pub(super) fn start_expand_step<'a>(
    tree: &'a WrittenPattern,
    patterns: &'a [PatternDefinition],
    state: &mut ExpandState<'a, '_>,
) -> Result<ExpandAction<'a>, PatternFault> {
    match &tree.head {
        PatternHead::Reference(name) => {
            if !state.active.insert(name.clone()) {
                return Err(PatternFault::Definition(name.clone()));
            }
            let definition = patterns
                .iter()
                .find(|def| def.name == *name)
                .ok_or_else(|| PatternFault::Definition(name.clone()))?;
            let remaining_branches: Vec<&WrittenPattern> =
                definition.alternatives.iter().rev().collect();
            if state.stack.is_empty() {
                state.stack.reserve(4_usize);
            }
            state.stack.push(ExpandFrame::RefBranches {
                tree,
                ref_name: name,
                remaining_branches,
                collected: Vec::new(),
            });
            Ok(ExpandAction::Start(&definition.body))
        }
        PatternHead::Kinds(words) | PatternHead::Except(words) => {
            let head = if matches!(tree.head, PatternHead::Kinds(_)) {
                ExpandedHead::Kinds(words.clone())
            } else {
                ExpandedHead::Except(words.clone())
            };
            let mut base = ExpandedPattern {
                binds: Vec::new(),
                self_aliases: Vec::new(),
                head,
                class: tree.class,
                spatial: tree.spatial.clone(),
                properties: Vec::new(),
                edges: Vec::new(),
            };
            if let CaptureName::Named(name) = &tree.bind {
                base.binds.push(name.clone());
            }
            base.properties.extend(tree.properties.iter().cloned());
            Ok(push_edge_groups(&mut state.stack, tree, vec![base]))
        }
    }
}

/// Deliver completed shapes to the active parent expansion frame.
pub(super) fn deliver_expand_step<'a>(
    shapes: Vec<ExpandedPattern>,
    vocabulary: &KindVocabulary,
    node_count: Count,
    state: &mut ExpandState<'a, '_>,
) -> Result<ExpandAction<'a>, PatternFault> {
    let Some(top) = state.stack.last_mut() else {
        return Ok(ExpandAction::Completed(shapes));
    };
    match top {
        ExpandFrame::RefBranches {
            remaining_branches,
            collected,
            ..
        } => {
            if collected.len() + shapes.len() > MAX_EXPANDED_BRANCHES {
                return Err(PatternFault::Range);
            }
            collected.extend(shapes);
            if let Some(next_branch) = remaining_branches.pop() {
                return Ok(ExpandAction::Start(next_branch));
            }
            let Some(ExpandFrame::RefBranches {
                tree,
                ref_name,
                collected: mut finished_branches,
                ..
            }) = state.stack.pop()
            else {
                return Err(PatternFault::Element);
            };
            drop(state.active.take(ref_name));
            for base in &mut finished_branches {
                expand_self::attach_local_pattern(base, tree)?;
            }
            Ok(push_edge_groups(&mut state.stack, tree, finished_branches))
        }
        ExpandFrame::EdgeGroups {
            acc, pending_edge, ..
        } => {
            let ControlFlow::Break(edge) =
                std::mem::replace(pending_edge, ControlFlow::Continue(()))
            else {
                return Err(PatternFault::Element);
            };
            let current_acc = std::mem::take(acc);
            *acc = expand_edges::apply_expanded_edge(
                current_acc,
                edge,
                shapes,
                vocabulary,
                node_count,
            )?;
            Ok(ExpandAction::Advance)
        }
    }
}

/// Advance the active `EdgeGroups` frame on top of `stack`.
pub(super) fn advance_expand_step<'a>(
    stack: &mut Vec<ExpandFrame<'a>>,
) -> Result<ExpandAction<'a>, PatternFault> {
    let Some(ExpandFrame::EdgeGroups {
        tree,
        bases,
        group_idx,
        edge_idx,
        acc,
        out,
        pending_edge,
    }) = stack.last_mut()
    else {
        return Err(PatternFault::Element);
    };
    let group = if group_idx.0 == 0 {
        tree.edges.as_slice()
    } else {
        match tree.edge_alternatives.get(group_idx.0 - 1) {
            Some(alt) => alt.as_slice(),
            None => &[],
        }
    };
    if let Some(edge) = group.get(edge_idx.0) {
        edge_idx.0 += 1;
        *pending_edge = ControlFlow::Break(edge);
        return Ok(ExpandAction::Start(&edge.target));
    }
    if out.len() + acc.len() > MAX_EXPANDED_BRANCHES {
        return Err(PatternFault::Range);
    }
    out.extend(std::mem::take(acc));
    group_idx.0 += 1;
    if group_idx.0 <= tree.edge_alternatives.len() {
        *edge_idx = Count::ZERO;
        *acc = if group_idx.0 == tree.edge_alternatives.len() {
            std::mem::take(bases)
        } else {
            Vec::from(bases.as_slice())
        };
        return Ok(ExpandAction::Advance);
    }
    let Some(ExpandFrame::EdgeGroups {
        out: finished_out, ..
    }) = stack.pop()
    else {
        return Err(PatternFault::Element);
    };
    Ok(ExpandAction::Completed(finished_out))
}
