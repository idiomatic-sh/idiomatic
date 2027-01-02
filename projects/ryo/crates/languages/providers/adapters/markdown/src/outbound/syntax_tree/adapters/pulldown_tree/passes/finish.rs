//! Document finalization: link definitions, reference counts, and absent-node mask.

use super::super::schemas;
use super::super::types::{
    MdNode, MdNodeRecord, MdSlice, NodeLink, ReadCount, RefCount, SourcePos, TextRange,
};
use super::arena::{self, ArenaBuilder};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, EMPTY_KIND_MASK};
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
            let start_idx = schemas::u32_to_usize(start.0);
            let end_idx = schemas::u32_to_usize(end.0);
            let count = if let Some(lbl) = builder.storage.text_buf.0.get(start_idx..end_idx) {
                if let Some(&hits) = builder.storage.footnote_ref_counts.get(lbl) {
                    hits
                } else {
                    RefCount(0_i64)
                }
            } else {
                RefCount(0_i64)
            };
            if let Some(slot) = builder.storage.nodes.get_mut(idx) {
                slot.binding_reads = ReadCount::Count(count);
            }
        }
    }

    if !builder.storage.link_defs.is_empty() {
        let mut defs = core::mem::take(&mut builder.storage.link_defs);
        defs.sort_unstable_by_key(|def| (def.start.0, def.end.0));
        let next = builder
            .storage
            .nodes
            .first()
            .map_or(NodeLink::None, |root| root.first_child);
        let mut merger = RootMerger {
            builder: &mut builder,
            prev: NodeLink::None,
            next,
        };
        for def in defs {
            let trim_end = SourcePos(schemas::trim_trailing_newlines(
                merger.builder.source,
                def.start.0,
                def.end.0,
            ));
            let span = schemas::file_span(merger.builder.bom, def.start, trim_end);
            let mut reads = RefCount(0_i64);
            if let Some(&count) = merger.builder.storage.link_ref_counts.get(&def.label) {
                reads = count;
            }
            let mut rec = arena::empty_record(Node::LinkDefinition, FieldCode::NO_FIELD, span);
            let lbl_range = merger.builder.intern(MdSlice(&def.label.0));
            rec.static_name = lbl_range;
            rec.qualified_name = lbl_range;
            rec.decoded_text = def.dest;
            rec.binding_reads = ReadCount::Count(reads);
            merger.insert_monotonic(rec);
        }
    }

    let mut present_nodes = EMPTY_KIND_MASK;
    for rec in &builder.storage.nodes {
        present_nodes.extend([syntax_types::kind_bits(Kind::Node(rec.kind))]);
    }
    let mut absent_nodes = EMPTY_KIND_MASK;
    for kind in Node::iter() {
        let bits = syntax_types::kind_bits(Kind::Node(kind));
        if present_nodes[bits] == Flag::Lowered {
            absent_nodes.extend([bits]);
        }
    }
    absent_nodes
}

/// Monotonic root-child merger advancing once across `Document` children for sorted insertions.
struct RootMerger<'a, 'src> {
    /// Owning arena builder receiving inserted link-definition records.
    builder: &'a mut ArenaBuilder<'src>,
    /// Immediately preceding root child before the current insertion position.
    prev: NodeLink,
    /// Next uninspected existing root child (always `span.start > last_inserted_start` when present).
    next: NodeLink,
}

impl RootMerger<'_, '_> {
    /// Insert one sorted `MdNodeRecord` as a direct child of `Document` in amortized O(1).
    fn insert_monotonic(&mut self, record: MdNodeRecord) {
        let new_idx_usize = self.builder.storage.nodes.len();
        let new_idx = schemas::checked_u32(new_idx_usize);
        let new_node = MdNode(new_idx);
        let new_start = record.span.start;
        self.builder.storage.nodes.push(record);

        while let NodeLink::Node(cur) = self.next {
            #[cfg(test)]
            {
                self.builder.storage.link_def_steps.0 = self
                    .builder
                    .storage
                    .link_def_steps
                    .0
                    .saturating_add(1_usize);
            }
            let cur_idx = schemas::u32_to_usize(cur.0);
            let Some(cur_rec) = self.builder.storage.nodes.get(cur_idx).copied() else {
                self.next = NodeLink::None;
                break;
            };
            if cur_rec.span.start > new_start {
                break;
            }
            self.prev = NodeLink::Node(cur);
            self.next = cur_rec.next_sibling;
        }

        if let Some(new_slot) = self.builder.storage.nodes.get_mut(new_idx_usize) {
            new_slot.prev_sibling = self.prev;
            new_slot.next_sibling = self.next;
        }
        self.link_prev_to_new(new_node);
        match self.next {
            NodeLink::Node(cur) => {
                let cur_idx = schemas::u32_to_usize(cur.0);
                if let Some(cur_slot) = self.builder.storage.nodes.get_mut(cur_idx) {
                    cur_slot.prev_sibling = NodeLink::Node(new_node);
                }
            }
            NodeLink::None => {
                if let Some(root_slot) = self.builder.storage.nodes.first_mut() {
                    root_slot.last_child = NodeLink::Node(new_node);
                }
            }
        }
        self.prev = NodeLink::Node(new_node);
    }

    /// Wire either `self.prev.next_sibling` or `root.first_child` to point at `new_node`.
    fn link_prev_to_new(&mut self, new_node: MdNode) {
        match self.prev {
            NodeLink::Node(prev_node) => {
                let prev_idx = schemas::u32_to_usize(prev_node.0);
                if let Some(prev_slot) = self.builder.storage.nodes.get_mut(prev_idx) {
                    prev_slot.next_sibling = NodeLink::Node(new_node);
                }
            }
            NodeLink::None => {
                if let Some(root_slot) = self.builder.storage.nodes.first_mut() {
                    root_slot.first_child = NodeLink::Node(new_node);
                }
            }
        }
    }
}
