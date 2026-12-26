//! Lazy canonical dotted `QualifiedName` path resolution for TOML syntax trees.

use super::super::schemas;
use super::super::types::{NodeDetail, NodeLink, PathTable, TomlNodeId, TomlTreeArena};
use crate::domain::nodes::types::Node;
use std::collections::HashMap;

/// Join a base canonical dotted path and a canonical segment or dotted suffix.
fn join_path(base: &str, suffix: &str) -> Box<str> {
    if base.is_empty() {
        return suffix.into();
    }
    if suffix.is_empty() {
        return base.into();
    }
    let mut out = String::with_capacity(base.len().saturating_add(suffix.len()).saturating_add(1_usize));
    out.push_str(base);
    out.push('.');
    out.push_str(suffix);
    out.into_boxed_str()
}

/// Append a numeric index to a canonical dotted path for arrays and array-of-tables.
fn join_index(base: &str, index: usize) -> Box<str> {
    if base.is_empty() {
        return format!("{index}").into_boxed_str();
    }
    format!("{base}.{index}").into_boxed_str()
}

/// Assign canonical dotted paths to `key_id` and every `KeySegment` under it, returning the full path.
fn assign_key_paths(
    arena: &TomlTreeArena,
    key_id: TomlNodeId,
    base: &str,
    by_id: &mut [Box<str>],
) -> Box<str> {
    let mut running = base.to_owned();
    let Some(key_node) = arena.nodes.get(usize::try_from(key_id.0).unwrap_or(0_usize)) else {
        return running.into_boxed_str();
    };
    let mut cursor = key_node.first_child;
    while let NodeLink::Node(seg_id) = cursor {
        let Some(seg) = arena.nodes.get(usize::try_from(seg_id.0).unwrap_or(0_usize)) else {
            break;
        };
        if let NodeDetail::String { decoded, .. } = seg.detail {
            let text = schemas::decoded_str(arena, decoded);
            if !running.is_empty() {
                running.push('.');
            }
            schemas::push_canonical_segment(text, &mut running);
        }
        if let Some(slot) = by_id.get_mut(usize::try_from(seg_id.0).unwrap_or(0_usize)) {
            *slot = running.as_str().into();
        }
        cursor = seg.next_sibling;
    }
    let full: Box<str> = running.into_boxed_str();
    if let Some(slot) = by_id.get_mut(usize::try_from(key_id.0).unwrap_or(0_usize)) {
        *slot = full.clone();
    }
    full
}

/// Assign canonical dotted paths to a value subtree (`Pair` value or `Array` element).
fn assign_value_paths(
    arena: &TomlTreeArena,
    value_id: TomlNodeId,
    path: Box<str>,
    by_id: &mut [Box<str>],
) {
    let mut stack: Vec<(TomlNodeId, Box<str>)> = vec![(value_id, path)];
    while let Some((node_id, current_path)) = stack.pop() {
        let idx = usize::try_from(node_id.0).unwrap_or(0_usize);
        let Some(node) = arena.nodes.get(idx) else {
            continue;
        };
        if let Some(slot) = by_id.get_mut(idx) {
            *slot = current_path.clone();
        }
        match node.kind {
            Node::InlineTable => {
                let mut cursor = node.first_child;
                while let NodeLink::Node(pair_id) = cursor {
                    let pair_idx = usize::try_from(pair_id.0).unwrap_or(0_usize);
                    let Some(pair) = arena.nodes.get(pair_idx) else {
                        break;
                    };
                    let pair_path = match pair.key_child {
                        NodeLink::Node(key_id) => {
                            assign_key_paths(arena, key_id, &current_path, by_id)
                        }
                        NodeLink::Absent => current_path.clone(),
                    };
                    if let Some(slot) = by_id.get_mut(pair_idx) {
                        *slot = pair_path.clone();
                    }
                    if let NodeLink::Node(child_val) = pair.value_child {
                        stack.push((child_val, pair_path));
                    }
                    cursor = pair.next_sibling;
                }
            }
            Node::Array => {
                let mut cursor = node.first_child;
                let mut elem_index = 0_usize;
                while let NodeLink::Node(elem_id) = cursor {
                    let elem_path = join_index(&current_path, elem_index);
                    stack.push((elem_id, elem_path));
                    elem_index = elem_index.saturating_add(1_usize);
                    cursor = arena
                        .nodes
                        .get(usize::try_from(elem_id.0).unwrap_or(0_usize))
                        .map_or(NodeLink::Absent, |child| child.next_sibling);
                }
            }
            Node::Document
            | Node::Table
            | Node::ArrayTable
            | Node::Pair
            | Node::Key
            | Node::KeySegment
            | Node::String
            | Node::Integer
            | Node::Float
            | Node::Boolean
            | Node::Datetime => {}
        }
    }
}

/// Build the complete canonical dotted `QualifiedName` table for `arena` in one linear pass.
pub(in super::super) fn collect_paths(arena: &TomlTreeArena) -> PathTable {
    let mut by_id: Vec<Box<str>> = vec!["".into(); arena.nodes.len()];
    let Some(root) = arena.nodes.first() else {
        return PathTable {
            by_id: by_id.into_boxed_slice(),
        };
    };
    let mut array_table_counts: HashMap<Box<str>, usize> = HashMap::new();
    let mut cursor = root.first_child;
    while let NodeLink::Node(child_id) = cursor {
        let child_idx = usize::try_from(child_id.0).unwrap_or(0_usize);
        let Some(child) = arena.nodes.get(child_idx) else {
            break;
        };
        match child.kind {
            Node::Pair => {
                let pair_path = match child.key_child {
                    NodeLink::Node(key_id) => assign_key_paths(arena, key_id, "", &mut by_id),
                    NodeLink::Absent => "".into(),
                };
                if let Some(slot) = by_id.get_mut(child_idx) {
                    *slot = pair_path.clone();
                }
                if let NodeLink::Node(val_id) = child.value_child {
                    assign_value_paths(arena, val_id, pair_path, &mut by_id);
                }
            }
            Node::Table => {
                let table_path = match child.key_child {
                    NodeLink::Node(key_id) => assign_key_paths(arena, key_id, "", &mut by_id),
                    NodeLink::Absent => "".into(),
                };
                if let Some(slot) = by_id.get_mut(child_idx) {
                    *slot = table_path.clone();
                }
                assign_table_entries(arena, child.first_child, &table_path, &mut by_id);
            }
            Node::ArrayTable => {
                let raw_header = match child.key_child {
                    NodeLink::Node(key_id) => assign_key_paths(arena, key_id, "", &mut by_id),
                    NodeLink::Absent => "".into(),
                };
                let count_entry = array_table_counts
                    .entry(raw_header.clone())
                    .or_insert(0_usize);
                let index = *count_entry;
                *count_entry = index.saturating_add(1_usize);
                let indexed_path = join_index(&raw_header, index);
                if let Some(slot) = by_id.get_mut(child_idx) {
                    *slot = indexed_path.clone();
                }
                assign_table_entries(arena, child.first_child, &indexed_path, &mut by_id);
            }
            Node::Document
            | Node::Key
            | Node::KeySegment
            | Node::Array
            | Node::InlineTable
            | Node::String
            | Node::Integer
            | Node::Float
            | Node::Boolean
            | Node::Datetime => {}
        }
        cursor = child.next_sibling;
    }
    PathTable {
        by_id: by_id.into_boxed_slice(),
    }
}

/// Assign canonical dotted paths to every `Pair` entry inside a `[table]` or `[[array-table]]`.
fn assign_table_entries(
    arena: &TomlTreeArena,
    first_child: NodeLink,
    table_path: &str,
    by_id: &mut [Box<str>],
) {
    let mut cursor = first_child;
    while let NodeLink::Node(entry_id) = cursor {
        let entry_idx = usize::try_from(entry_id.0).unwrap_or(0_usize);
        let Some(entry) = arena.nodes.get(entry_idx) else {
            break;
        };
        if entry.kind == Node::Pair {
            let pair_path = match entry.key_child {
                NodeLink::Node(key_id) => assign_key_paths(arena, key_id, table_path, by_id),
                NodeLink::Absent => join_path(table_path, ""),
            };
            if let Some(slot) = by_id.get_mut(entry_idx) {
                *slot = pair_path.clone();
            }
            if let NodeLink::Node(val_id) = entry.value_child {
                assign_value_paths(arena, val_id, pair_path, by_id);
            }
        }
        cursor = entry.next_sibling;
    }
}
