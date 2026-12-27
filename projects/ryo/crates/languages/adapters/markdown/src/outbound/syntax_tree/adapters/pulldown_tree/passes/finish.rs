//! Document finalization: link definitions, reference counts, blank lines, and token bucketing.

use super::super::schemas;
use super::super::types::{MdNode, MdNodeRecord, NodeLink, ReadCount, SourcePos, TextRange};
use super::parse::{self, ArenaBuilder};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{FieldCode, Flag};
use strum::IntoEnumIterator as _;

/// Insert `LinkDefinition` nodes in source order, populate definition read counts, and compute `absent_nodes`.
pub(super) fn finish_document(mut builder: ArenaBuilder<'_>) -> KindMask {
    let total_nodes = builder.storage.nodes.len();
    for idx in 0..total_nodes {
        let Some(rec) = builder.storage.nodes.get(idx).copied() else {
            continue;
        };
        if rec.kind == Node::FootnoteDefinition
            && let TextRange::Present { start, end } = rec.static_name
        {
            let start_idx = usize::try_from(start.0).unwrap_or(0_usize);
            let end_idx = usize::try_from(end.0).unwrap_or(0_usize);
            let count = builder
                .storage
                .text_buf
                .0
                .get(start_idx..end_idx)
                .and_then(|lbl| builder.storage.footnote_ref_counts.get(lbl))
                .copied()
                .unwrap_or(0_i64);
            if let Some(slot) = builder.storage.nodes.get_mut(idx) {
                slot.binding_reads = ReadCount::Count(count);
            }
        }
    }

    if !builder.storage.link_defs.is_empty() {
        let mut defs = core::mem::take(&mut builder.storage.link_defs);
        defs.sort_unstable_by_key(|def| (def.start.0, def.end.0));
        let mut cursor = RootMergeCursor {
            prev: NodeLink::None,
            next: builder
                .storage
                .nodes
                .first()
                .map_or(NodeLink::None, |root| root.first_child),
        };
        for def in defs {
            let trim_end = SourcePos(schemas::trim_trailing_newlines(
                builder.source,
                def.start.0,
                def.end.0,
            ));
            let span = schemas::file_span(builder.bom, def.start, trim_end);
            let reads = builder
                .storage
                .link_ref_counts
                .get(&def.label)
                .copied()
                .unwrap_or(0_i64);
            let mut rec = parse::empty_record(Node::LinkDefinition, FieldCode::NO_FIELD, span);
            let lbl_range = builder.intern(&def.label);
            rec.static_name = lbl_range;
            rec.qualified_name = lbl_range;
            rec.decoded_text = def.dest;
            rec.binding_reads = ReadCount::Count(reads);
            insert_root_child_monotonic(&mut builder, &mut cursor, rec);
        }
    }

    let mut present_nodes = KindMask::EMPTY;
    for rec in &builder.storage.nodes {
        present_nodes.extend([syntax_types::kind_bits(Kind::Node(rec.kind))]);
    }
    let mut absent_nodes = KindMask::EMPTY;
    for kind in Node::iter() {
        let bits = syntax_types::kind_bits(Kind::Node(kind));
        if present_nodes[bits] == Flag::Lowered {
            absent_nodes.extend([bits]);
        }
    }
    absent_nodes
}

/// Monotonic merge cursor advancing once across root `Document` children for sorted insertions.
struct RootMergeCursor {
    /// Immediately preceding root child before the current insertion position.
    prev: NodeLink,
    /// Next uninspected existing root child (always `span.start > last_inserted_start` when present).
    next: NodeLink,
}

/// Insert one sorted `MdNodeRecord` as a direct child of `Document` in amortized O(1) via `cursor`.
fn insert_root_child_monotonic(
    builder: &mut ArenaBuilder<'_>,
    cursor: &mut RootMergeCursor,
    record: MdNodeRecord,
) {
    let new_idx_usize = builder.storage.nodes.len();
    let new_idx = schemas::checked_u32(new_idx_usize);
    let new_node = MdNode(new_idx);
    let new_start = record.span.start;
    builder.storage.nodes.push(record);

    while let NodeLink::Node(cur) = cursor.next {
        #[cfg(test)]
        {
            builder.storage.link_def_steps = builder.storage.link_def_steps.saturating_add(1_usize);
        }
        let cur_idx = usize::try_from(cur.0).unwrap_or(usize::MAX);
        let Some(cur_rec) = builder.storage.nodes.get(cur_idx).copied() else {
            cursor.next = NodeLink::None;
            break;
        };
        if cur_rec.span.start > new_start {
            break;
        }
        cursor.prev = NodeLink::Node(cur);
        cursor.next = cur_rec.next_sibling;
    }

    if let Some(new_slot) = builder.storage.nodes.get_mut(new_idx_usize) {
        new_slot.prev_sibling = cursor.prev;
        new_slot.next_sibling = cursor.next;
    }
    link_prev_to_new(builder, cursor.prev, new_node);
    match cursor.next {
        NodeLink::Node(cur) => {
            let cur_idx = usize::try_from(cur.0).unwrap_or(usize::MAX);
            if let Some(cur_slot) = builder.storage.nodes.get_mut(cur_idx) {
                cur_slot.prev_sibling = NodeLink::Node(new_node);
            }
        }
        NodeLink::None => {
            if let Some(root_slot) = builder.storage.nodes.first_mut() {
                root_slot.last_child = NodeLink::Node(new_node);
            }
        }
    }
    cursor.prev = NodeLink::Node(new_node);
}

/// Wire either `prev_link.next_sibling` or `root.first_child` to point at `new_node`.
fn link_prev_to_new(builder: &mut ArenaBuilder<'_>, prev_link: NodeLink, new_node: MdNode) {
    match prev_link {
        NodeLink::Node(prev_node) => {
            let prev_idx = usize::try_from(prev_node.0).unwrap_or(usize::MAX);
            if let Some(prev_slot) = builder.storage.nodes.get_mut(prev_idx) {
                prev_slot.next_sibling = NodeLink::Node(new_node);
            }
        }
        NodeLink::None => {
            if let Some(root_slot) = builder.storage.nodes.first_mut() {
                root_slot.first_child = NodeLink::Node(new_node);
            }
        }
    }
}
