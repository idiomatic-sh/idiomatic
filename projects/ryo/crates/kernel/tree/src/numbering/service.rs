//! Build ordered postings, parent-relative ordinals and structured summaries.
use super::interface::{ChildPlace, Numbering};
/// Slot of a grammar field or kind in its posting lists.
type Bucket = usize;
/// A bit index in the grammar’s structural summary.
type GrammarBit = u16;
use crate::tree_read::schema::PostingState;
use crate::tree_read::service::{children_of_columns, slot, span_of_columns};
use crate::tree_read::types::FileColumns;
use crate::tree_read::types::{
    ChildOrdinal, ElementSets, EmbeddedMapping, FieldCode, KindBits, MaskWord, Rootedness,
};
use crate::tree_write::types::{FileTreeWriter, Segment, Structure};
use ryo_table::{ByteSpan, Offset, Position};

/// Append an element to a grammar posting list, extending the vocabulary if necessary.
pub(crate) fn list(buckets: &mut Vec<Vec<Position>>, code: Bucket, id: Position) {
    if buckets.len() <= code {
        buckets.resize_with(code + 1, Vec::new);
    }
    if let Some(bucket) = buckets.get_mut(code) {
        bucket.push(id);
    }
}

/// Mark a grammar code in the bounded structural summary.
fn mark(words: &mut [MaskWord], code: GrammarBit) {
    if let Some(word) = words.get_mut(usize::from(code / 64)) {
        *word = MaskWord::from(u64::from(*word) | (1 << (code % 64)));
    }
}

impl<I> Numbering<I> for FileTreeWriter<'_, I> {
    fn assign_child(&mut self, id: Position) -> ChildPlace {
        if let Some(node) = self.open.last_mut() {
            let ordinal = node.next;
            node.next = ChildOrdinal::from(u32::from(ordinal).saturating_add(1));
            return ChildPlace {
                parent: node.position,
                ordinal,
            };
        }
        match self.segment {
            Segment::File => ChildPlace {
                parent: id,
                ordinal: ChildOrdinal::from(0),
            },
            Segment::Embedded(host, _) => {
                let columns = &self.tree.columns;
                let previous = columns
                    .segments
                    .iter()
                    .filter(|segment| segment.host == host)
                    .count();
                ChildPlace {
                    parent: host,
                    ordinal: ChildOrdinal::from(
                        u32::try_from(children_of_columns(columns, host).len() + previous)
                            .unwrap_or(u32::MAX),
                    ),
                }
            }
        }
    }
    fn map_span(&self, start: Offset, end: Offset) -> ByteSpan {
        match self.segment {
            Segment::File => ByteSpan { start, end },
            Segment::Embedded(_, EmbeddedMapping::Exact(base)) => {
                let translate =
                    |offset| Offset::from(u32::from(base).saturating_add(u32::from(offset)));
                ByteSpan {
                    start: translate(start),
                    end: translate(end),
                }
            }
            Segment::Embedded(host, EmbeddedMapping::WholeHost) => {
                span_of_columns(&self.tree.columns, host)
            }
        }
    }
    fn record_element(&mut self, id: Position, parent: Position, kind: KindBits, field: FieldCode) {
        let columns = &mut self.tree.columns;
        list(
            &mut columns.topology.by_field,
            usize::from(u16::from(field)),
            id,
        );
        if self.mode == Structure::Plain {
            return;
        }
        let root = if id == parent {
            Rootedness::Root
        } else {
            Rootedness::Child
        };
        let parent_kind = columns.kind.get(slot(parent)).copied().unwrap_or_default();
        columns.sets.push(ElementSets {
            parent_kind,
            root,
            ..Default::default()
        });
        if id != parent
            && let Some(summary) = columns.sets.get_mut(slot(parent))
        {
            mark(&mut summary.child_kinds.0, u16::from(kind));
            mark(&mut summary.child_fields.0, u16::from(field));
        }
        for (set, ancestors) in columns
            .enclosing_sets
            .iter()
            .zip(&mut columns.topology.enclosing)
        {
            let code = u16::from(parent_kind);
            let parent_matches = set
                .0
                .get(usize::from(code / 64))
                .is_some_and(|word| u64::from(*word) & (1 << (code % 64)) != 0);
            let absent = Position::from(u32::MAX);
            let ancestor = if root == Rootedness::Root {
                absent
            } else if parent_matches {
                parent
            } else {
                ancestors.get(slot(parent)).copied().unwrap_or(absent)
            };
            ancestors.push(ancestor);
        }
    }
    fn publish_postings(&mut self)
    where
        I: instrumentation::Instruments,
    {
        if self.tree.columns.topology.by_kind.state == PostingState::Ready {
            return;
        }
        let mut build = || build_kind_postings(&mut self.tree.columns);
        match &self.tree.instruments {
            Some(kit) => kit.measure(
                crate::tree_read::types::FileTreePoint::Postings.into(),
                build,
            ),
            None => build(),
        }
    }
}
/// Build the flat per-kind CSR posting lists in two linear passes over `columns.kind`.
fn build_kind_postings(columns: &mut FileColumns) {
    let by_kind = &mut columns.topology.by_kind;
    by_kind.offsets.clear();
    by_kind.positions.clear();
    let count = columns.kind.len();
    if count == 0_usize {
        by_kind.state = PostingState::Ready;
        return;
    }
    assert!(
        u32::try_from(count).is_ok(),
        "element count exceeds the kind posting offset range"
    );
    let max_kind = columns
        .kind
        .iter()
        .copied()
        .map(|kind| usize::from(u16::from(kind)))
        .max()
        .unwrap_or(0_usize);
    let offset_len = max_kind + 2_usize;
    by_kind.offsets.resize(offset_len, 0_u32);
    let offsets = by_kind.offsets.as_mut_slice();
    for &kind in &columns.kind {
        let slot_index = usize::from(u16::from(kind)) + 1_usize;
        if let Some(bucket) = offsets.get_mut(slot_index) {
            *bucket += 1_u32;
        }
    }
    let mut running = 0_u32;
    for offset in offsets.iter_mut() {
        running += *offset;
        *offset = running;
    }
    by_kind.positions.resize(count, Position::from(0_u32));
    let positions = by_kind.positions.as_mut_slice();
    for (raw_position, &kind) in (0_u32..).zip(&columns.kind) {
        let bucket_index = usize::from(u16::from(kind));
        if let Some(cursor) = offsets.get_mut(bucket_index) {
            let write_at = usize::try_from(*cursor).unwrap_or(usize::MAX);
            if let Some(dest) = positions.get_mut(write_at) {
                *dest = Position::from(raw_position);
            }
            *cursor += 1_u32;
        }
    }
    offsets.rotate_right(1_usize);
    if let Some(first) = offsets.first_mut() {
        *first = 0_u32;
    }
    by_kind.state = PostingState::Ready;
}
