//! Assign final token positions once the segment's complete node prefix is known.
use super::types::{Completion, FileTreeWriter, OpenNode, Segment};
use crate::{
    numbering::interface::Numbering as _,
    tree_read::{
        schema::SegmentRange,
        schema::{position, slot},
        types::{ChildOrdinal, FieldCode, FileColumns, KindBits},
    },
};
use ryo_table::{Count, Offset, Position};
/// Append the segment's column blocks, repair its child links and publish decoded text.
pub(super) fn close_segment<I>(writer_state: &mut FileTreeWriter<'_, I>)
where
    I: instrumentation::Instruments,
{
    let first = writer_state.tree.columns.kind.len();
    if writer_state.segment == Segment::File {
        writer_state.tree.columns.topology.nodes = Count::from(first);
    }
    let mut pending = std::mem::take(&mut writer_state.pending);
    let columns = &mut writer_state.tree.columns;
    let after = first.saturating_add(pending.len());
    columns.kind.extend(pending.iter().map(|token| token.kind));
    columns
        .field
        .extend(pending.iter().map(|token| token.field));
    columns
        .topology
        .parent
        .extend(pending.iter().map(|token| token.parent));
    columns
        .ordinal
        .extend(pending.iter().map(|token| token.ordinal));
    columns
        .topology
        .span
        .extend(pending.iter().map(|token| token.span));
    columns
        .topology
        .child_range
        .resize(after, Position::from(0)..Position::from(0));
    columns
        .topology
        .subtree_end
        .extend((first..after).map(|index| position(index + 1)));
    for (index, token) in pending.drain(..).enumerate() {
        let id = position(first + index);
        let topology = &mut writer_state.tree.columns.topology;
        if let Some(range) = topology.child_range.get(slot(token.parent))
            && let Some(place) = topology.children.get_mut(
                slot(range.start).saturating_add(slot(Position::from(u32::from(token.ordinal)))),
            )
        {
            *place = id;
        }
        writer_state.record_element(id, token.parent, token.kind, token.field);
    }
    writer_state.pending = pending;
    let decoded = &mut writer_state.tree.columns.decoded;
    for record in &mut decoded.pending {
        record.key = position(first.saturating_add(slot(record.key)));
    }
    if decoded.ready.is_empty() {
        std::mem::swap(&mut decoded.ready, &mut decoded.pending);
    } else {
        decoded.ready.append(&mut decoded.pending);
    }
    let segment_end = position(writer_state.tree.columns.kind.len());
    if let Segment::Embedded(host, _) = writer_state.segment {
        writer_state.tree.columns.segments.push(SegmentRange {
            host,
            root: writer_state.segment_start,
            end: segment_end,
            tokens: position(first),
        });
    }
    writer_state.segment = Segment::File;
    writer_state.segment_start = segment_end;
}

/// Finish the current node’s ordered children and source byte extent.
pub(super) fn close_node<I>(writer_state: &mut FileTreeWriter<'_, I>, end: Offset)
where
    I: instrumentation::Instruments,
{
    let Some(node) = writer_state.open.pop() else {
        return;
    };
    let byte_end = writer_state.map_span(end, end).end;
    let columns = &mut writer_state.tree.columns;
    let from = columns.topology.children.len();
    let count = slot(Position::from(u32::from(node.next)));
    assert!(
        count <= slot(Position::from(u32::MAX)).saturating_sub(from),
        "child column exceeds the tree position range"
    );
    columns
        .topology
        .children
        .resize(from + count, Position::from(0));
    // Node IDs are known now. Tokens fill their original ordinals once their
    // segment's node prefix is complete, without a second list of token IDs.
    for child in writer_state.written.drain(node.written..) {
        if let Some(ordinal) = columns.ordinal.get(slot(child))
            && let Some(place) = columns
                .topology
                .children
                .get_mut(from.saturating_add(slot(Position::from(u32::from(*ordinal)))))
        {
            *place = child;
        }
    }
    let at = slot(node.position);
    if let Some(range) = columns.topology.child_range.get_mut(at) {
        *range = position(from)..position(columns.topology.children.len());
    }
    if let Some(stop) = columns.topology.subtree_end.get_mut(at) {
        *stop = position(columns.kind.len());
    }
    if crate::tree_read::service::implied(&columns.topology.implied, node.position)
        == crate::tree_read::types::Implied::No
        && let Some(span) = columns.topology.span.get_mut(at)
    {
        span.end = byte_end.max(span.start);
    }
    writer_state.cursor = writer_state.cursor.max(end);
    if writer_state.open.is_empty() {
        close_segment(writer_state);
    }
}

/// Owned buffer for one file’s decoded text.
type TextArena = String;
/// Byte offset within the arena.
type ByteIndex = usize;
/// Append one spelling to the file text arena and return its byte range.
pub(super) fn append_text(
    arena: &mut TextArena,
    text: crate::tree_read::schema::Spelling<'_>,
) -> std::ops::Range<ByteIndex> {
    let start = arena.len();
    arena.push_str(text);
    start..arena.len()
}

/// Recycle any populated lookup and attached-tree indexes before writing.
pub(super) fn invalidate(columns: &mut FileColumns) {
    let spare = columns
        .topology
        .spare
        .get_mut()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(index) = columns.topology.by_start.take() {
        ryo_table::row_lookup::service::give_back(index, spare);
    }
    if let Some(index) = columns.topology.by_end.take() {
        ryo_table::row_lookup::service::give_back(index, spare);
    }
    drop(columns.topology.attached.take());
    drop(columns.roots.take());
}

/// Exclusive writer access prevents publishing a probe until a reader has seen the columns.
pub(super) fn resume<I>(writer: &mut FileTreeWriter<'_, I>) {
    if writer.state == Completion::Finished {
        invalidate(&mut writer.tree.columns);
        writer.state = Completion::Open;
    }
}

/// Open a node in preorder and record its parent-relative ordinal.
pub(super) fn attach_node<I>(
    writer_state: &mut FileTreeWriter<'_, I>,
    kind: KindBits,
    field: FieldCode,
    start: Offset,
) where
    I: instrumentation::Instruments,
{
    resume(writer_state);
    let id = position(writer_state.tree.columns.kind.len());
    if !writer_state.open.is_empty() {
        writer_state.written.push(id);
    }
    let crate::numbering::interface::ChildPlace { parent, ordinal } = writer_state.assign_child(id);
    let span = writer_state.map_span(start, start);
    let columns = &mut writer_state.tree.columns;
    columns.kind.push(kind);
    columns.field.push(field);
    columns.topology.parent.push(parent);
    columns.topology.span.push(span);
    columns.ordinal.push(ordinal);
    columns
        .topology
        .child_range
        .push(Position::from(0)..Position::from(0));
    columns
        .topology
        .subtree_end
        .push(position(columns.kind.len()));
    writer_state.record_element(id, parent, kind, field);
    writer_state.open.push(OpenNode {
        position: id,
        next: ChildOrdinal::from(0),
        written: writer_state.written.len(),
    });
    writer_state.cursor = writer_state.cursor.max(start);
}
