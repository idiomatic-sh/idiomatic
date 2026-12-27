//! Pure flat-arena child, sibling, and direct-token selection helpers for `CssTreeService`.

use super::super::types::{CssNode, CssNodeRecord, NodeLink, SingleFieldMatch, TokenRange};
use ryo_language::walk::concepts::syntax_tree::schema::{
    FieldChild, SiblingEdges, SyntaxToken, TokenSelection, TokenSignificance,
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
    match nodes.get(usize::try_from(node.0).unwrap_or(usize::MAX)) {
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
    let Some(range) = ranges.get(usize::try_from(node.0).unwrap_or(usize::MAX)) else {
        return;
    };
    let start = usize::try_from(range.start.0).unwrap_or(0);
    let end = usize::try_from(range.end.0).unwrap_or(0);
    let Some(slice) = tokens.get(start..end) else {
        return;
    };
    match selection {
        TokenSelection::All => out.extend_from_slice(slice),
        TokenSelection::SignificantOnly => {
            for &tok in slice {
                if tok.significance == TokenSignificance::Significant {
                    out.push(tok);
                }
            }
        }
        TokenSelection::Only(mask) => {
            for &tok in slice {
                if mask[tok.kind] == Flag::Raised {
                    out.push(tok);
                }
            }
        }
    }
}
