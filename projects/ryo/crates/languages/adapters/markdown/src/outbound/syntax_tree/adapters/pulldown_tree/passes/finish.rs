//! Document finalization: link definitions, reference counts, blank lines, and token bucketing.

use super::super::schemas;
use super::super::types::{MdNode, MdNodeRecord, NodeLink, ReadCount, SourcePos, TextRange};
use super::parse::{self, ArenaBuilder};
use super::tokens;
use crate::domain::nodes::types::Node;
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{FieldCode, Flag, TokenDemand};

/// Insert `LinkDefinition` nodes in source order, populate definition read counts, and bucket tokens.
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
        defs.sort_by_key(|def| (def.start.0, def.end.0));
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
            rec.decoded_text = builder.intern(&def.dest);
            rec.binding_reads = ReadCount::Count(reads);
            insert_root_child_sorted(&mut builder, rec);
        }
    }

    if builder.demand == TokenDemand::WithTokens {
        tokens::emit_blank_lines(
            builder.storage,
            &mut builder.token_kinds,
            builder.source,
            builder.bom,
        );
        tokens::bucket_tokens(builder.storage);
    }
    builder.token_kinds
}

/// Insert one `MdNodeRecord` as a direct child of `Document` maintaining ascending `span.start` order.
fn insert_root_child_sorted(builder: &mut ArenaBuilder<'_>, record: MdNodeRecord) {
    let new_idx_usize = builder.storage.nodes.len();
    let new_idx = u32::try_from(new_idx_usize).unwrap_or(u32::MAX);
    let new_node = MdNode(new_idx);
    let new_start = record.span.start;
    builder.storage.nodes.push(record);

    let mut prev_link = NodeLink::None;
    let mut cursor = builder
        .storage
        .nodes
        .first()
        .map_or(NodeLink::None, |root| root.first_child);
    let mut inserted = Flag::Lowered;
    while let NodeLink::Node(cur) = cursor {
        let cur_idx = usize::try_from(cur.0).unwrap_or(usize::MAX);
        let Some(cur_rec) = builder.storage.nodes.get(cur_idx).copied() else {
            break;
        };
        if cur_rec.span.start > new_start {
            if let Some(new_slot) = builder.storage.nodes.get_mut(new_idx_usize) {
                new_slot.prev_sibling = prev_link;
                new_slot.next_sibling = NodeLink::Node(cur);
            }
            if let Some(cur_slot) = builder.storage.nodes.get_mut(cur_idx) {
                cur_slot.prev_sibling = NodeLink::Node(new_node);
            }
            link_prev_to_new(builder, prev_link, new_node);
            inserted = Flag::Raised;
            break;
        }
        prev_link = NodeLink::Node(cur);
        cursor = cur_rec.next_sibling;
    }
    if inserted == Flag::Lowered {
        if let Some(new_slot) = builder.storage.nodes.get_mut(new_idx_usize) {
            new_slot.prev_sibling = prev_link;
        }
        link_prev_to_new(builder, prev_link, new_node);
        if let Some(root_slot) = builder.storage.nodes.first_mut() {
            root_slot.last_child = NodeLink::Node(new_node);
        }
    }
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
