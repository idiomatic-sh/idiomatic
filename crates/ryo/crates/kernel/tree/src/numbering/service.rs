//! Build ordered postings, parent-relative ordinals and structured summaries.
use super::interface::{ChildPlace, Numbering};
/// Slot of a grammar field or kind in its posting lists.
type Bucket = usize;
/// A bit index in the grammar’s structural summary.
type GrammarBit = u16;
use crate::tree_read::service::{children_of_columns, slot, span_of_columns};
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

impl<I> Numbering for FileTreeWriter<'_, I> {
    fn assign_child(&mut self, id: Position) -> ChildPlace {
        let state = self.as_mut();
        if let Some(node) = state.open.last_mut() {
            let ordinal = node.next;
            node.next = ChildOrdinal::from(u32::from(ordinal).saturating_add(1));
            return ChildPlace {
                parent: node.position,
                ordinal,
            };
        }
        match state.segment {
            Segment::File => ChildPlace {
                parent: id,
                ordinal: ChildOrdinal::from(0),
            },
            Segment::Embedded(host, _) => {
                let columns = &state.tree.as_ref().columns;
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
        let state = self.as_ref();
        match state.segment {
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
                span_of_columns(&state.tree.as_ref().columns, host)
            }
        }
    }
    fn record_element(&mut self, id: Position, parent: Position, kind: KindBits, field: FieldCode) {
        let state = self.as_mut();
        let columns = &mut state.tree.as_mut().columns;
        list(
            &mut columns.topology.by_kind,
            usize::from(u16::from(kind)),
            id,
        );
        list(
            &mut columns.topology.by_field,
            usize::from(u16::from(field)),
            id,
        );
        if state.mode == Structure::Plain {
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
}
