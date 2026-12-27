//! Pure `TryFrom` expansion of pattern disjunctions and `contains_self` into concrete shapes.
mod edges;
mod lifecycle;
mod self_match;

use self::edges::apply_expanded_edge;
use crate::pattern_plan::types::PatternFault;
use rustc_hash::FxHashSet;
use ryo_relations::description::types::KindVocabulary;
use ryo_ryoql::pattern::types::{
    CaptureName, EdgeKeySpec, ElementClass, NodeProperty, PatternDefinition, PatternEdge,
    PatternHead, PatternPath, Quantifier, WrittenPattern, WrittenSpatialFilter,
};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;
use ryo_tree::tree_read::types::KindBits;
use std::collections::BTreeMap;
use std::ops::ControlFlow;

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

/// Record any self-match aliases on one `ExpandedPattern` node into `map`.
fn record_node_self_aliases(map: &mut BTreeMap<WordText, WordText>, node: &ExpandedPattern) {
    if let Some(canonical) = node.binds.first() {
        map.extend(
            node.self_aliases
                .iter()
                .map(|alias| (alias.clone(), canonical.clone())),
        );
    }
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

/// Attach `tree`'s local bind, spatial filter, and properties onto one base shape.
fn attach_local_to_base(
    base: &mut ExpandedPattern,
    tree: &WrittenPattern,
) -> Result<(), PatternFault> {
    if let CaptureName::Named(name) = &tree.bind {
        base.binds.push(name.clone());
    }
    if tree.spatial != WrittenSpatialFilter::Any {
        if base.spatial != WrittenSpatialFilter::Any && base.spatial != tree.spatial {
            return Err(PatternFault::Element);
        }
        base.spatial = tree.spatial.clone();
    }
    base.properties.extend(tree.properties.iter().cloned());
    Ok(())
}

/// Attach `tree`'s local bind, spatial filter, and properties onto every base shape.
fn attach_pattern_locals(
    bases: &mut [ExpandedPattern],
    tree: &WrittenPattern,
) -> Result<(), PatternFault> {
    bases
        .iter_mut()
        .try_for_each(|base| attach_local_to_base(base, tree))
}

/// Clone a slice of expanded base shapes when multiple edge alternatives share them.
fn clone_patterns(bases: &[ExpandedPattern]) -> Vec<ExpandedPattern> {
    bases.to_vec()
}

/// Select the edge slice for `group_idx` (`0` = primary `edges`, `1..` = `edge_alternatives`).
fn edge_group(tree: &WrittenPattern, group_idx: usize) -> &[PatternEdge] {
    if group_idx == 0 {
        tree.edges.as_slice()
    } else {
        tree.edge_alternatives
            .get(group_idx - 1)
            .map_or(&[], Vec::as_slice)
    }
}

/// Explicit stack frame for iterative DNF expansion of `WrittenPattern` trees.
enum ExpandFrame<'a> {
    /// Collecting expanded alternatives of a `@pattern` reference before attaching `tree`'s locals.
    RefBranches {
        /// Pattern node referencing `@ref_name`.
        tree: &'a WrittenPattern,
        /// Referenced pattern definition name currently active for cycle detection.
        ref_name: &'a WordText,
        /// Remaining unexpanded definition branches (stored in reverse pop order).
        remaining_branches: Vec<&'a WrittenPattern>,
        /// Expanded base shapes accumulated from completed definition branches.
        collected: Vec<ExpandedPattern>,
    },
    /// Expanding edge groups (`edges` and `edge_alternatives`) on `tree`.
    EdgeGroups {
        /// Pattern node whose edge groups are being expanded.
        tree: &'a WrittenPattern,
        /// Shared base shapes for remaining edge alternatives (empty when no alternatives remain).
        bases: Vec<ExpandedPattern>,
        /// Index of the current edge group (`0` = `tree.edges`, `1..` = `tree.edge_alternatives`).
        group_idx: usize,
        /// Next edge index within the active edge group.
        edge_idx: usize,
        /// Partially expanded shapes accumulated across edges in the active group.
        acc: Vec<ExpandedPattern>,
        /// Completed shapes accumulated across finished edge groups.
        out: Vec<ExpandedPattern>,
        /// Active edge awaiting expansion of its `edge.target` subtree.
        pending_edge: ControlFlow<&'a PatternEdge>,
    },
}

/// Remove a finished `@pattern` reference name from the active cycle-detection set.
fn leave_active_ref(active: &mut FxHashSet<WordText>, name: &WordText) {
    drop(active.take(name));
}

/// Begin expanding edge groups for `tree` starting from `bases`, or finish immediately if edgeless.
fn finish_or_push_edges<'a>(
    tree: &'a WrittenPattern,
    bases: Vec<ExpandedPattern>,
    stack: &mut Vec<ExpandFrame<'a>>,
) -> ControlFlow<Vec<ExpandedPattern>> {
    if tree.edges.is_empty() && tree.edge_alternatives.is_empty() {
        return ControlFlow::Break(bases);
    }
    let (acc, saved_bases) = if tree.edge_alternatives.is_empty() {
        (bases, Vec::new())
    } else {
        (clone_patterns(&bases), bases)
    };
    stack.push(ExpandFrame::EdgeGroups {
        tree,
        bases: saved_bases,
        group_idx: 0,
        edge_idx: 0,
        acc,
        out: Vec::new(),
        pending_edge: ControlFlow::Continue(()),
    });
    ControlFlow::Continue(())
}

/// Start expanding `tree`, returning either an immediate leaf result or pushing a frame onto `stack`.
fn start_pattern<'a>(
    tree: &'a WrittenPattern,
    patterns: &'a [PatternDefinition],
    active: &mut FxHashSet<WordText>,
    stack: &mut Vec<ExpandFrame<'a>>,
) -> Result<ControlFlow<Vec<ExpandedPattern>, &'a WrittenPattern>, PatternFault> {
    match &tree.head {
        PatternHead::Reference(name) => {
            if !active.insert(name.clone()) {
                return Err(PatternFault::Definition(name.clone()));
            }
            let definition = patterns
                .iter()
                .find(|def| def.name == *name)
                .ok_or_else(|| PatternFault::Definition(name.clone()))?;
            let remaining_branches: Vec<&WrittenPattern> =
                definition.alternatives.iter().rev().collect();
            stack.push(ExpandFrame::RefBranches {
                tree,
                ref_name: name,
                remaining_branches,
                collected: Vec::new(),
            });
            Ok(ControlFlow::Continue(&definition.body))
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
            attach_local_to_base(&mut base, tree)?;
            Ok(match finish_or_push_edges(tree, vec![base], stack) {
                ControlFlow::Break(done) => ControlFlow::Break(done),
                ControlFlow::Continue(()) => ControlFlow::Continue(tree),
            })
        }
    }
}

/// Step outcome for one iteration of the `ExpandedShapes` stack machine.
enum ExpandAction<'a> {
    /// Start expanding another nested `WrittenPattern`.
    Start(&'a WrittenPattern),
    /// Deliver completed expanded shapes to the parent frame (or return if stack is empty).
    Completed(Vec<ExpandedPattern>),
    /// Advance the active `EdgeGroups` frame on top of the stack.
    Advance,
}

/// Deliver completed sub-expression `shapes` into the parent frame on top of `stack`.
fn deliver_completed_shapes<'a>(
    shapes: Vec<ExpandedPattern>,
    stack: &mut Vec<ExpandFrame<'a>>,
    active: &mut FxHashSet<WordText>,
    vocabulary: &KindVocabulary,
    node_count: Count,
) -> Result<ExpandAction<'a>, PatternFault> {
    let Some(top) = stack.last_mut() else {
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
            }) = stack.pop()
            else {
                return Err(PatternFault::Element);
            };
            leave_active_ref(active, ref_name);
            attach_pattern_locals(&mut finished_branches, tree)?;
            Ok(match finish_or_push_edges(tree, finished_branches, stack) {
                ControlFlow::Break(done) => ExpandAction::Completed(done),
                ControlFlow::Continue(()) => ExpandAction::Advance,
            })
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
            *acc = apply_expanded_edge(current_acc, edge, shapes, vocabulary, node_count)?;
            Ok(ExpandAction::Advance)
        }
    }
}

/// Advance the active `EdgeGroups` frame on top of `stack` by one edge or one edge group.
fn advance_edge_groups<'a>(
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
    let group = edge_group(tree, *group_idx);
    if let Some(edge) = group.get(*edge_idx) {
        *edge_idx += 1;
        *pending_edge = ControlFlow::Break(edge);
        return Ok(ExpandAction::Start(&edge.target));
    }
    if out.len() + acc.len() > MAX_EXPANDED_BRANCHES {
        return Err(PatternFault::Range);
    }
    out.extend(std::mem::take(acc));
    *group_idx += 1;
    if *group_idx <= tree.edge_alternatives.len() {
        *edge_idx = 0;
        *acc = if *group_idx == tree.edge_alternatives.len() {
            std::mem::take(bases)
        } else {
            clone_patterns(bases)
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
        let mut stack: Vec<ExpandFrame<'_>> = Vec::new();
        let mut action = ExpandAction::Start(root);
        loop {
            action = match action {
                ExpandAction::Start(pattern) => {
                    let prev_len = stack.len();
                    match start_pattern(pattern, patterns, active, &mut stack)? {
                        ControlFlow::Break(shapes) => ExpandAction::Completed(shapes),
                        ControlFlow::Continue(next_branch) => {
                            if stack.len() > prev_len
                                && matches!(stack.last(), Some(ExpandFrame::RefBranches { .. }))
                            {
                                ExpandAction::Start(next_branch)
                            } else {
                                ExpandAction::Advance
                            }
                        }
                    }
                }
                ExpandAction::Completed(shapes) => {
                    if stack.is_empty() {
                        return Ok(Self(shapes));
                    }
                    deliver_completed_shapes(shapes, &mut stack, active, vocabulary, node_count)?
                }
                ExpandAction::Advance => advance_edge_groups(&mut stack)?,
            };
        }
    }
}
