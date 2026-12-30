//! Child enumeration and field-child lookup helpers for `HtmlTreeReader`.

use super::super::schemas;
use super::super::types::{ArenaNodeKind, ChildCount, HtmlArena, HtmlNode, NodeIdx};
use super::arena_ops::{self, NONE_NODE};
use super::facts;
use crate::domain::fields::types::Field;
use ryo_language::FieldCode;
use ryo_language::walk::concepts::syntax_tree::schema::FieldChild;

/// Count total children (attributes, nodes, template fragment) starting at `first_child` in O(k).
#[inline]
pub(in super::super) fn count_children(arena: &HtmlArena, first_child: NodeIdx) -> ChildCount {
    let mut count = 0_usize;
    let mut cur = first_child;
    while let Ok(idx) = arena_ops::node_index(cur) {
        let Some(child) = arena.nodes.get(idx.0) else {
            break;
        };
        count += 1_usize;
        cur = child.next_sibling;
    }
    ChildCount(count)
}

/// Append all direct children of `node` into `out`.
pub(in super::super) fn push_children(arena: &HtmlArena, node: HtmlNode, out: &mut Vec<HtmlNode>) {
    let Ok(entry) = facts::resolve_node(arena, node) else {
        return;
    };
    if entry.first_child == NONE_NODE {
        return;
    }
    let total = count_children(arena, entry.first_child).0;
    out.reserve(total);
    let attr_field = FieldCode::from(Field::Attribute);
    let content_field = FieldCode::from(Field::Content);
    let mut index = 0_usize;
    let mut cur = entry.first_child;
    while let Ok(idx) = arena_ops::node_index(cur) {
        let Some(child) = arena.nodes.get(idx.0) else {
            break;
        };
        let field = match child.kind {
            ArenaNodeKind::Attribute => attr_field,
            ArenaNodeKind::DocumentFragment => content_field,
            ArenaNodeKind::Document
            | ArenaNodeKind::DocumentType
            | ArenaNodeKind::Element
            | ArenaNodeKind::Text
            | ArenaNodeKind::Comment => FieldCode::NO_FIELD,
        };
        out.push(HtmlNode {
            idx: cur,
            field,
            edges: schemas::sibling_edges_at(index, total),
        });
        index += 1_usize;
        cur = child.next_sibling;
    }
}

/// Append direct children of `node` matching `field` into `out`.
pub(in super::super) fn push_field_children(
    arena: &HtmlArena,
    node: HtmlNode,
    field: FieldCode,
    out: &mut Vec<HtmlNode>,
) {
    let Ok(entry) = facts::resolve_node(arena, node) else {
        return;
    };
    if entry.kind != ArenaNodeKind::Element || entry.first_child == NONE_NODE {
        return;
    }
    let attr_field = FieldCode::from(Field::Attribute);
    let content_field = FieldCode::from(Field::Content);
    let total = count_children(arena, entry.first_child).0;
    if field == attr_field {
        let mut index = 0_usize;
        let mut cur = entry.first_child;
        while let Ok(idx) = arena_ops::node_index(cur) {
            let Some(child) = arena.nodes.get(idx.0) else {
                break;
            };
            if child.kind != ArenaNodeKind::Attribute {
                break;
            }
            out.push(HtmlNode {
                idx: cur,
                field: attr_field,
                edges: schemas::sibling_edges_at(index, total),
            });
            index += 1_usize;
            cur = child.next_sibling;
        }
    } else if field == content_field
        && let Ok(last_i) = arena_ops::node_index(entry.last_child)
        && let Some(last_node) = arena.nodes.get(last_i.0)
        && last_node.kind == ArenaNodeKind::DocumentFragment
    {
        out.push(HtmlNode {
            idx: entry.last_child,
            field: content_field,
            edges: schemas::sibling_edges_at(total.saturating_sub(1_usize), total),
        });
    } else {
        // Unrecognized field code yields no children.
    }
}

/// Lookup single vs multiple direct child matching `field` on `node`.
pub(in super::super) fn find_field_child(
    arena: &HtmlArena,
    node: HtmlNode,
    field: FieldCode,
) -> FieldChild<HtmlNode> {
    let Ok(entry) = facts::resolve_node(arena, node) else {
        return FieldChild::Absent;
    };
    if entry.kind != ArenaNodeKind::Element || entry.first_child == NONE_NODE {
        return FieldChild::Absent;
    }
    let attr_field = FieldCode::from(Field::Attribute);
    let content_field = FieldCode::from(Field::Content);
    if field == attr_field {
        if let Ok(first_i) = arena_ops::node_index(entry.first_child)
            && let Some(first_node) = arena.nodes.get(first_i.0)
            && first_node.kind == ArenaNodeKind::Attribute
        {
            FieldChild::Multiple
        } else {
            FieldChild::Absent
        }
    } else if field == content_field
        && let Ok(last_i) = arena_ops::node_index(entry.last_child)
        && let Some(last_node) = arena.nodes.get(last_i.0)
        && last_node.kind == ArenaNodeKind::DocumentFragment
    {
        let total = count_children(arena, entry.first_child).0;
        FieldChild::Single(HtmlNode {
            idx: entry.last_child,
            field: content_field,
            edges: schemas::sibling_edges_at(total.saturating_sub(1_usize), total),
        })
    } else {
        FieldChild::Absent
    }
}
