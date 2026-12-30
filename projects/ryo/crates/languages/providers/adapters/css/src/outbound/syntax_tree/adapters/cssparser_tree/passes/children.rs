//! Pure flat-arena child, sibling, and direct-token selection helpers for `CssTreeService`.

use super::super::constants::WALK_STACK_INIT_CAP;
use super::super::schemas;
use super::super::types::{
    CssNode, CssNodeRecord, FrameLeave, NodeLink, SingleFieldMatch, TokenRange, WalkFrame,
};
use crate::domain::syntax::types::{self as syntax_types, Kind};
use ryo_language::walk::concepts::syntax_tree::schema::{
    FieldChild, NodeFacts, NodeOperator, OperatorTag, SiblingEdges, SyntaxToken, TokenProbe,
    TokenSelection,
};
use ryo_language::{FieldCode, Flag};

/// Closed lookup result for one indexed `CssNodeRecord` slot.
enum NodeSlot<'a> {
    /// Index resolved to a valid arena node record.
    Found(&'a CssNodeRecord),
    /// Index was out of range.
    Missing,
}

/// Fetch a `CssNodeRecord` from the flat arena slice.
#[inline]
fn record(nodes: &[CssNodeRecord], node: CssNode) -> NodeSlot<'_> {
    match nodes.get(schemas::u32_to_usize(node.0)) {
        Some(rec) => NodeSlot::Found(rec),
        None => NodeSlot::Missing,
    }
}

/// Classify whether `node` has previous and/or next siblings in the arena.
#[inline]
pub(in super::super) fn sibling_edges(nodes: &[CssNodeRecord], node: CssNode) -> SiblingEdges {
    let NodeSlot::Found(rec) = record(nodes, node) else {
        return SiblingEdges::Both;
    };
    match (rec.prev_sibling, rec.next_sibling) {
        (NodeLink::Node(_), NodeLink::Node(_)) => SiblingEdges::Both,
        (NodeLink::None, NodeLink::Node(_)) => SiblingEdges::NoPrev,
        (NodeLink::Node(_), NodeLink::None) => SiblingEdges::NoNext,
        (NodeLink::None, NodeLink::None) => SiblingEdges::Neither,
    }
}

/// Append all direct children of `node` in source order into `out`.
pub(in super::super) fn push_children(
    nodes: &[CssNodeRecord],
    node: CssNode,
    out: &mut Vec<CssNode>,
) {
    let NodeSlot::Found(rec) = record(nodes, node) else {
        return;
    };
    let mut cursor = rec.first_child;
    while let NodeLink::Node(child) = cursor {
        out.push(child);
        cursor = match record(nodes, child) {
            NodeSlot::Found(child_rec) => child_rec.next_sibling,
            NodeSlot::Missing => NodeLink::None,
        };
    }
}

/// Append all direct children of `node` matching `field` into `out`.
pub(in super::super) fn push_field_children(
    nodes: &[CssNodeRecord],
    node: CssNode,
    field: FieldCode,
    out: &mut Vec<CssNode>,
) {
    let NodeSlot::Found(rec) = record(nodes, node) else {
        return;
    };
    let mut cursor = rec.first_child;
    while let NodeLink::Node(child) = cursor {
        let NodeSlot::Found(child_rec) = record(nodes, child) else {
            break;
        };
        if child_rec.field == field {
            out.push(child);
        }
        cursor = child_rec.next_sibling;
    }
}

/// Resolve the unique direct child of `node` matching `field`.
pub(in super::super) fn find_field_child(
    nodes: &[CssNodeRecord],
    node: CssNode,
    field: FieldCode,
) -> FieldChild<CssNode> {
    let NodeSlot::Found(rec) = record(nodes, node) else {
        return FieldChild::Absent;
    };
    let mut matched = SingleFieldMatch::Absent;
    let mut cursor = rec.first_child;
    while let NodeLink::Node(child) = cursor {
        let NodeSlot::Found(child_rec) = record(nodes, child) else {
            break;
        };
        if child_rec.field == field {
            match matched {
                SingleFieldMatch::Absent => matched = SingleFieldMatch::Single(child),
                SingleFieldMatch::Single(_) => return FieldChild::Multiple,
            }
        }
        cursor = child_rec.next_sibling;
    }
    match matched {
        SingleFieldMatch::Absent => FieldChild::Absent,
        SingleFieldMatch::Single(single) => FieldChild::Single(single),
    }
}

/// Append direct tokens owned by `node` filtered by `selection` into `out`.
pub(in super::super) fn push_selected_tokens(
    ranges: &[TokenRange],
    tokens: &[SyntaxToken],
    node: CssNode,
    selection: TokenSelection,
    out: &mut Vec<SyntaxToken>,
) {
    let Some(range) = ranges.get(schemas::u32_to_usize(node.0)) else {
        return;
    };
    let start = schemas::u32_to_usize(range.start.0);
    let end = schemas::u32_to_usize(range.end.0);
    let Some(slice) = tokens.get(start..end) else {
        return;
    };
    if selection == TokenSelection::All {
        out.extend_from_slice(slice);
        return;
    }
    for &tok in slice {
        if selection[TokenProbe {
            kind: tok.kind,
            significance: tok.significance,
        }] == Flag::Raised
        {
            out.push(tok);
        }
    }
}

/// Build `NodeFacts` from one CSS arena record.
#[inline]
pub(in super::super) fn record_facts(record: &CssNodeRecord) -> NodeFacts {
    let tag = match record.operator {
        NodeOperator::Absent => OperatorTag::Absent,
        NodeOperator::Present { kind, .. } => OperatorTag::Kind(kind),
    };
    NodeFacts {
        kind: syntax_types::kind_bits(Kind::Node(record.kind)),
        field: record.field,
        tag,
        span: record.span,
    }
}

/// Nesting count inside `DescendStructuralOnly` subtrees during CSS preorder traversal.
#[repr(transparent)]
#[derive(Clone, Copy)]
struct StructuralDepth(usize);

/// Next event yielded by [`CssPreorderStack::next_event`].
pub(in super::super) enum CssWalkEvent<'a> {
    /// Traversal stack is exhausted.
    Done,
    /// Post-order exit notification for a previously entered CSS node.
    Leave(CssNode),
    /// Next child node record ready for visitor interest check.
    Node {
        /// Node handle.
        node: CssNode,
        /// Borrowed arena record.
        record: &'a CssNodeRecord,
    },
}

/// Explicit iterative traversal stack for `CssPreorderWalkService`.
pub(in super::super) struct CssPreorderStack<'a> {
    /// Borrowed CSS arena node slice.
    nodes: &'a [CssNodeRecord],
    /// Active frame stack.
    frames: Vec<WalkFrame>,
    /// Nesting count of `DescendStructuralOnly` frames.
    depth: StructuralDepth,
}

impl<'a> CssPreorderStack<'a> {
    /// Initialize traversal with the root frame's first child and leave action.
    #[inline]
    pub(in super::super) fn new(
        nodes: &'a [CssNodeRecord],
        first_child: NodeLink,
        leave: FrameLeave,
    ) -> Self {
        let mut frames = Vec::with_capacity(WALK_STACK_INIT_CAP);
        frames.push(WalkFrame {
            next: first_child,
            leave,
        });
        Self {
            nodes,
            frames,
            depth: StructuralDepth(0_usize),
        }
    }

    /// Record entry into a `DescendStructuralOnly` subtree.
    #[inline]
    pub(in super::super) fn enter_structural(&mut self) {
        self.depth.0 = self.depth.0.saturating_add(1_usize);
    }

    /// Whether traversal is inside a `DescendStructuralOnly` subtree.
    #[inline]
    pub(in super::super) const fn in_structural_only(&self) -> Flag {
        if self.depth.0 > 0_usize {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Push a child sibling-chain frame with its exit leave action.
    #[inline]
    pub(in super::super) fn push(&mut self, next: NodeLink, leave: FrameLeave) {
        self.frames.push(WalkFrame { next, leave });
    }

    /// Advance the explicit sibling-chain stack to the next leave or child node event.
    #[inline]
    pub(in super::super) fn next_event(&mut self) -> CssWalkEvent<'a> {
        while let Some(top) = self.frames.last_mut() {
            let current = match top.next {
                NodeLink::None => {
                    if let Some(frame) = self.frames.pop() {
                        match frame.leave {
                            FrameLeave::None => {}
                            FrameLeave::Leave(leaving) => return CssWalkEvent::Leave(leaving),
                            FrameLeave::LeaveStructural(leaving) => {
                                self.depth.0 = self.depth.0.saturating_sub(1_usize);
                                return CssWalkEvent::Leave(leaving);
                            }
                        }
                    }
                    continue;
                }
                NodeLink::Node(node) => node,
            };
            let Some(record) = self.nodes.get(schemas::u32_to_usize(current.0)) else {
                top.next = NodeLink::None;
                continue;
            };
            top.next = record.next_sibling;
            return CssWalkEvent::Node {
                node: current,
                record,
            };
        }
        CssWalkEvent::Done
    }
}
