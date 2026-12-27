//! Single-step state transitions for iterative DNF expansion of `WrittenPattern` trees.

use super::edges::apply_expanded_edge;
use super::edges::build::attach_local_to_base;
use super::lifecycle::ExpandedBuildFrame;
use super::{ExpandedHead, ExpandedPattern, MAX_EXPANDED_BRANCHES};
use crate::pattern_plan::types::PatternFault;
use rustc_hash::FxHashSet;
use ryo_relations::description::types::KindVocabulary;
use ryo_ryoql::pattern::types::{
    CaptureName, PatternDefinition, PatternEdge, PatternHead, WrittenPattern,
};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;
use std::collections::BTreeMap;
use std::ops::ControlFlow;

/// Record any self-match aliases on one `ExpandedPattern` node into `map`.
pub(super) fn record_node_self_aliases(
    map: &mut BTreeMap<WordText, WordText>,
    node: &ExpandedPattern,
) {
    if let Some(canonical) = node.binds.first() {
        map.extend(
            node.self_aliases
                .iter()
                .map(|alias| (alias.clone(), canonical.clone())),
        );
    }
}

/// Capture non-recursive fields and edge headers of `pat` into a deferred clone frame.
pub(super) fn build_expanded_clone_frame(pat: &ExpandedPattern) -> ExpandedBuildFrame {
    ExpandedBuildFrame::from_pattern(pat)
}

/// Reassemble one `ExpandedPattern` from `frame` and the tail of `results`.
pub(super) fn finish_expanded_clone_frame(
    frame: ExpandedBuildFrame,
    results: &mut Vec<ExpandedPattern>,
) -> ExpandedPattern {
    frame.finish_into(results)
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

/// Step outcome for one iteration of the `ExpandedShapes` stack machine.
pub(super) enum ExpandAction<'a> {
    /// Start expanding another nested `WrittenPattern`.
    Start(&'a WrittenPattern),
    /// Deliver completed expanded shapes to the parent frame (or return if stack is empty).
    Completed(Vec<ExpandedPattern>),
    /// Advance the active `EdgeGroups` frame on top of the stack.
    Advance,
}

/// Closed completion status for [`PatternExpander`]'s frame stack.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ExpanderStatus {
    /// All pending frames have finished.
    Done,
    /// At least one parent frame remains on the stack.
    Pending,
}

/// Cohesive state machine for iterative DNF expansion of `WrittenPattern` trees.
pub(super) struct PatternExpander<'a, 'b> {
    /// Declared `@pattern` definitions.
    patterns: &'a [PatternDefinition],
    /// Provider kind vocabulary.
    vocabulary: &'a KindVocabulary,
    /// Boundary between grammar nodes and lexical tokens.
    node_count: Count,
    /// Currently active `@pattern` names for cycle detection.
    active: &'b mut FxHashSet<WordText>,
    /// Explicit expansion stack.
    stack: Vec<ExpandFrame<'a>>,
}

impl<'a, 'b> PatternExpander<'a, 'b> {
    /// Create a new expander with an empty frame stack.
    pub(super) fn new(
        patterns: &'a [PatternDefinition],
        vocabulary: &'a KindVocabulary,
        node_count: Count,
        active: &'b mut FxHashSet<WordText>,
    ) -> Self {
        Self {
            patterns,
            vocabulary,
            node_count,
            active,
            stack: Vec::new(),
        }
    }

    /// Report whether all expansion frames have finished.
    pub(super) fn status(&self) -> ExpanderStatus {
        if self.stack.is_empty() {
            ExpanderStatus::Done
        } else {
            ExpanderStatus::Pending
        }
    }

    /// Begin expanding edge groups for `tree` starting from `bases`, or finish immediately if edgeless.
    fn finish_or_push_edges(
        &mut self,
        tree: &'a WrittenPattern,
        bases: Vec<ExpandedPattern>,
    ) -> ControlFlow<Vec<ExpandedPattern>> {
        if tree.edges.is_empty() && tree.edge_alternatives.is_empty() {
            return ControlFlow::Break(bases);
        }
        let (acc, saved_bases) = if tree.edge_alternatives.is_empty() {
            (bases, Vec::new())
        } else {
            (Vec::from(bases.as_slice()), bases)
        };
        if self.stack.is_empty() {
            self.stack.reserve(4_usize);
        }
        self.stack.push(ExpandFrame::EdgeGroups {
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

    /// Start expanding `tree`, returning the next `ExpandAction`.
    pub(super) fn start_pattern(
        &mut self,
        tree: &'a WrittenPattern,
    ) -> Result<ExpandAction<'a>, PatternFault> {
        match &tree.head {
            PatternHead::Reference(name) => {
                if !self.active.insert(name.clone()) {
                    return Err(PatternFault::Definition(name.clone()));
                }
                let definition = self
                    .patterns
                    .iter()
                    .find(|def| def.name == *name)
                    .ok_or_else(|| PatternFault::Definition(name.clone()))?;
                let remaining_branches: Vec<&WrittenPattern> =
                    definition.alternatives.iter().rev().collect();
                if self.stack.is_empty() {
                    self.stack.reserve(4_usize);
                }
                self.stack.push(ExpandFrame::RefBranches {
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
                Ok(match self.finish_or_push_edges(tree, vec![base]) {
                    ControlFlow::Break(done) => ExpandAction::Completed(done),
                    ControlFlow::Continue(()) => ExpandAction::Advance,
                })
            }
        }
    }

    /// Deliver completed sub-expression `shapes` into the parent frame on top of `self.stack`.
    pub(super) fn deliver_completed(
        &mut self,
        shapes: Vec<ExpandedPattern>,
    ) -> Result<ExpandAction<'a>, PatternFault> {
        let Some(top) = self.stack.last_mut() else {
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
                }) = self.stack.pop()
                else {
                    return Err(PatternFault::Element);
                };
                drop(self.active.take(ref_name));
                for base in &mut finished_branches {
                    attach_local_to_base(base, tree)?;
                }
                Ok(match self.finish_or_push_edges(tree, finished_branches) {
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
                *acc = apply_expanded_edge(
                    current_acc,
                    edge,
                    shapes,
                    self.vocabulary,
                    self.node_count,
                )?;
                Ok(ExpandAction::Advance)
            }
        }
    }

    /// Advance the active `EdgeGroups` frame on top of `self.stack` by one edge or one edge group.
    pub(super) fn advance_edge_groups(&mut self) -> Result<ExpandAction<'a>, PatternFault> {
        let Some(ExpandFrame::EdgeGroups {
            tree,
            bases,
            group_idx,
            edge_idx,
            acc,
            out,
            pending_edge,
        }) = self.stack.last_mut()
        else {
            return Err(PatternFault::Element);
        };
        let group = if *group_idx == 0 {
            tree.edges.as_slice()
        } else {
            match tree.edge_alternatives.get(*group_idx - 1) {
                Some(alt) => alt.as_slice(),
                None => &[],
            }
        };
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
                Vec::from(bases.as_slice())
            };
            return Ok(ExpandAction::Advance);
        }
        let Some(ExpandFrame::EdgeGroups {
            out: finished_out, ..
        }) = self.stack.pop()
        else {
            return Err(PatternFault::Element);
        };
        Ok(ExpandAction::Completed(finished_out))
    }
}
