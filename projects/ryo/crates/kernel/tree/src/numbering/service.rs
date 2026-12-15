//! Measured parser column operations.
use super::interface::NumberingServicePort;
use crate::tree_read::constants::{
    SOFT_CAP_DECODED, SOFT_CAP_ELEMENTS, SOFT_CAP_FIELD_BUCKET, SOFT_CAP_SETS, SOFT_CAP_SPARSE,
    SOFT_CAP_TEXT_BYTES,
};
use crate::tree_read::schema::PostingState;
use crate::tree_read::schema::{KindPostings, SegmentRange};
use crate::tree_read::types::{
    ChildOrdinal, ChildPlace, Completion, ElementSets, EmbeddedMapping, FieldCode, Implied,
    KindBits, KindsPresent, MaskWord, OpenNode, PendingToken, Presence, Rootedness, Segment,
    Staging, Structure, SyntaxAcceptance,
};
use crate::tree_read::types::{FileColumns, FileTreePoint};
use instrumentation::Instruments;
use ryo_table::table::types::Count;
use ryo_table::table::types::Position;
use ryo_table::table::types::{ByteSpan, Offset};
/// A worker-local measured column operation.
#[derive(Clone)]
pub(super) struct NumberingService<I> {
    /// Selected measurement kit.
    instruments: I,
}
impl<I: Instruments> NumberingService<I> {
    /// Retain the caller's worker measurements.
    pub(super) fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I: Instruments> NumberingServicePort for NumberingService<I> {
    fn attach(
        &self,
        stage: &mut Staging,
        columns: &mut FileColumns,
        kind: KindBits,
        field: FieldCode,
        start: Offset,
    ) {
        attach_node(stage, columns, kind, field, start);
    }
    fn close(&self, stage: &mut Staging, columns: &mut FileColumns, end: Offset) {
        close_node(stage, columns, end);
    }
    fn stage(
        &self,
        stage: &mut Staging,
        columns: &mut FileColumns,
        kind: KindBits,
        field: FieldCode,
        start: Offset,
        end: Offset,
    ) -> super::types::StagedToken {
        pend(stage, columns, kind, field, start, end).map_or(
            super::types::StagedToken::Outside,
            super::types::StagedToken::Pending,
        )
    }
    fn reset(&self, columns: &mut FileColumns) {
        reset_columns(columns);
    }
    fn trim(&self, stage: &mut Staging, columns: &mut FileColumns) {
        stage.open.clear();
        stage.pending.clear();
        stage.written.clear();
        stage.logical.clear();
        stage.state = Completion::Open;
        stage.segment = Segment::File;
        stage.cursor = Offset::default();
        stage.segment_start = Position::from(0);
        stage.mode = Structure::Plain;
        stage.kinds = Count::default();
        stage.open.shrink_to(SOFT_CAP_ELEMENTS);
        stage.pending.shrink_to(SOFT_CAP_ELEMENTS);
        stage.written.shrink_to(SOFT_CAP_ELEMENTS);
        stage.logical.shrink_to(SOFT_CAP_TEXT_BYTES);
        let elem_cap = Count::from(SOFT_CAP_ELEMENTS);
        let field_cap = Count::from(SOFT_CAP_FIELD_BUCKET);
        let decoded_cap = Count::from(SOFT_CAP_DECODED);
        let sparse_cap = Count::from(SOFT_CAP_SPARSE);
        let sets_cap = Count::from(SOFT_CAP_SETS);
        shrink_vec(&mut columns.kind, elem_cap);
        shrink_vec(&mut columns.topology.parent, elem_cap);
        shrink_vec(&mut columns.field, elem_cap);
        shrink_vec(&mut columns.topology.span, elem_cap);
        shrink_vec(&mut columns.topology.subtree_end, elem_cap);
        shrink_vec(&mut columns.ordinal, elem_cap);
        shrink_vec(&mut columns.topology.child_range, elem_cap);
        shrink_vec(&mut columns.topology.children, elem_cap);
        shrink_vec(&mut columns.topology.by_kind.positions, elem_cap);
        for bucket in &mut columns.topology.by_field {
            shrink_vec(bucket, field_cap);
        }
        let decoded = &mut columns.decoded;
        shrink_vec(&mut decoded.ready, decoded_cap);
        shrink_vec(&mut decoded.pending, decoded_cap);
        shrink_vec(&mut columns.properties, sparse_cap);
        if columns.texts.capacity() > SOFT_CAP_TEXT_BYTES {
            columns.texts.shrink_to(SOFT_CAP_TEXT_BYTES);
        }
        shrink_vec(&mut columns.diagnostics, sparse_cap);
        shrink_vec(&mut columns.segments, sparse_cap);
        shrink_vec(&mut columns.topology.implied.previous, sparse_cap);
        shrink_vec(&mut columns.sets, sets_cap);
        for bucket in &mut columns.topology.enclosing {
            shrink_vec(bucket, elem_cap);
        }
    }
    fn kinds<'a>(&self, set: &'a KindsPresent) -> impl Iterator<Item = KindBits> + 'a {
        set.0.iter().enumerate().flat_map(|(word, mask)| {
            let mut value = u64::from(*mask);
            std::iter::from_fn(move || {
                if value == 0 {
                    return None;
                }
                let bit = value.trailing_zeros();
                value &= value - 1;
                let Ok(index) = usize::try_from(bit) else {
                    return None;
                };
                let raw = word.checked_mul(64)?.checked_add(index)?;
                match u16::try_from(raw) {
                    Ok(code) => Some(KindBits::from(code)),
                    Err(_) => None,
                }
            })
        })
    }

    fn presence_of(&self, set: &KindsPresent, kind: KindBits) -> Presence {
        let code = usize::from(u16::from(kind));
        if set
            .0
            .get(code / 64)
            .is_some_and(|mask| u64::from(*mask) & (1 << (code % 64)) != 0)
        {
            Presence::Present
        } else {
            Presence::Absent
        }
    }

    fn intersects(&self, set: &KindsPresent, clause: &KindsPresent) -> Presence {
        if set
            .0
            .iter()
            .zip(&clause.0)
            .any(|(file_word, clause_word)| u64::from(*file_word) & u64::from(*clause_word) != 0)
        {
            Presence::Present
        } else {
            Presence::Absent
        }
    }

    fn publish(&self, stage: &mut Staging, columns: &mut FileColumns) -> Count {
        while !stage.open.is_empty() {
            let cursor = stage.cursor;
            close_node(stage, columns, cursor);
        }
        if !stage.pending.is_empty() {
            close_segment(stage, columns);
        }

        if columns.topology.by_kind.state != PostingState::Ready {
            self.instruments
                .measure(FileTreePoint::Postings.into(), || {
                    build_kind_postings(columns);
                });
        }
        columns.topology.by_kind.positions.len().into()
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

/// Native address of an item within a contiguous storage column.
type StorageIndex = usize;
/// Convert a stored element position to its column index.
fn slot(id: Position) -> StorageIndex {
    usize::try_from(u32::from(id)).unwrap_or(usize::MAX)
}

/// Saturating grammar position assigned to an element slot.
fn position(index: StorageIndex) -> Position {
    Position::from(u32::try_from(index).unwrap_or(u32::MAX))
}

/// Borrow the source-order children of one element directly from tree columns.
fn children_of_columns(columns: &FileColumns, at: Position) -> &[Position] {
    columns
        .topology
        .child_range
        .get(slot(at))
        .and_then(|range| {
            columns
                .topology
                .children
                .get(slot(range.start)..slot(range.end))
        })
        .unwrap_or(&[])
}

/// Borrow the original source byte span of one element directly from tree columns.
fn span_of_columns(columns: &FileColumns, at: Position) -> ByteSpan {
    columns
        .topology
        .span
        .get(slot(at))
        .copied()
        .unwrap_or(ByteSpan {
            start: Offset::from(0),
            end: Offset::from(0),
        })
}

/// The parser records inferred positions in ascending order.
fn implied(positions: &crate::tree_read::schema::ImpliedPositions, at: Position) -> Implied {
    if positions.latest.is_some_and(|latest| {
        at == latest || (at < latest && positions.previous.binary_search(&at).is_ok())
    }) {
        Implied::Yes
    } else {
        Implied::No
    }
}

/// Offset in a posting list.
type Bucket = usize;
/// Bit within grammar summaries.
type GrammarBit = u16;

/// Append an element to a grammar posting list, extending the vocabulary if necessary.
fn list(buckets: &mut Vec<Vec<Position>>, code: Bucket, id: Position) {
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

/// Clear the flat kind CSR while preserving its reusable heap buffers.
fn invalidate_kind_postings(by_kind: &mut KindPostings) {
    by_kind.offsets.clear();
    by_kind.positions.clear();
    by_kind.state = PostingState::Stale;
}

/// Shrink an already-cleared `Vec` back to `cap` only when its capacity exceeds `cap`.
#[inline]
fn shrink_vec<T>(vec: &mut Vec<T>, cap: Count) {
    let limit = usize::from(cap);
    if vec.capacity() > limit {
        vec.shrink_to(limit);
    }
}

/// Assign the next ordinal of this parent.
fn assign_child(stage: &mut Staging, columns: &mut FileColumns, id: Position) -> ChildPlace {
    if let Some(node) = stage.open.last_mut() {
        let ordinal = node.next;
        node.next = ChildOrdinal::from(u32::from(ordinal).saturating_add(1));
        return ChildPlace {
            parent: node.position,
            ordinal,
        };
    }
    match stage.segment {
        Segment::File => ChildPlace {
            parent: id,
            ordinal: ChildOrdinal::from(0),
        },
        Segment::Embedded(host, _) => {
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
/// Map embedded coordinates into the outer file.
fn map_span(stage: &Staging, columns: &FileColumns, start: Offset, end: Offset) -> ByteSpan {
    match stage.segment {
        Segment::File => ByteSpan { start, end },
        Segment::Embedded(_, EmbeddedMapping::Exact(base)) => {
            let translate =
                |offset| Offset::from(u32::from(base).saturating_add(u32::from(offset)));
            ByteSpan {
                start: translate(start),
                end: translate(end),
            }
        }
        Segment::Embedded(host, EmbeddedMapping::WholeHost) => span_of_columns(columns, host),
    }
}
/// Record preorder and structural summaries.
fn record_element(
    stage: &mut Staging,
    columns: &mut FileColumns,
    id: Position,
    parent: Position,
    kind: KindBits,
    field: FieldCode,
) {
    list(
        &mut columns.topology.by_field,
        usize::from(u16::from(field)),
        id,
    );
    if stage.mode == Structure::Plain {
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
/// Clear all per-file columns and lazy indexes while preserving existing buffer capacities.
fn reset_columns(columns: &mut FileColumns) {
    columns.kind.clear();
    columns.topology.parent.clear();
    columns.field.clear();
    columns.topology.span.clear();
    columns.topology.subtree_end.clear();
    columns.ordinal.clear();
    columns.topology.child_range.clear();
    columns.topology.children.clear();
    columns.topology.nodes = Count::from(0);
    invalidate_kind_postings(&mut columns.topology.by_kind);
    for bucket in &mut columns.topology.by_field {
        bucket.clear();
    }
    columns.present.0.clear();
    let decoded = &mut columns.decoded;
    decoded.ready.clear();
    decoded.pending.clear();
    columns.properties.clear();
    columns.texts.clear();
    columns.diagnostics.clear();
    columns.acceptance = SyntaxAcceptance::Undetermined;
    columns.segments.clear();
    columns.topology.implied.latest = None;
    columns.topology.implied.previous.clear();
    columns.sets.clear();
    columns.enclosing_sets.clear();
    for bucket in &mut columns.topology.enclosing {
        bucket.clear();
    }
}

/// Append the segment's column blocks, repair its child links and publish decoded text.
fn close_segment(stage: &mut Staging, columns: &mut FileColumns) {
    let first = columns.kind.len();
    if stage.segment == Segment::File {
        columns.topology.nodes = Count::from(first);
    }
    let mut pending = std::mem::take(&mut stage.pending);

    if !pending.is_empty() && columns.topology.by_kind.state == PostingState::Ready {
        invalidate_kind_postings(&mut columns.topology.by_kind);
    }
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
        let topology = &mut columns.topology;
        if let Some(range) = topology.child_range.get(slot(token.parent))
            && let Some(place) = topology.children.get_mut(
                slot(range.start).saturating_add(slot(Position::from(u32::from(token.ordinal)))),
            )
        {
            *place = id;
        }
        record_element(stage, columns, id, token.parent, token.kind, token.field);
    }
    stage.pending = pending;
    let decoded = &mut columns.decoded;
    for record in &mut decoded.pending {
        record.key = position(first.saturating_add(slot(record.key)));
    }
    if decoded.ready.is_empty() {
        std::mem::swap(&mut decoded.ready, &mut decoded.pending);
    } else {
        decoded.ready.append(&mut decoded.pending);
    }
    let segment_end = position(columns.kind.len());
    if let Segment::Embedded(host, _) = stage.segment {
        columns.segments.push(SegmentRange {
            host,
            root: stage.segment_start,
            end: segment_end,
            tokens: position(first),
        });
    }
    stage.segment = Segment::File;
    stage.segment_start = segment_end;
}

/// Finish the current node’s ordered children and source byte extent.
fn close_node(stage: &mut Staging, columns: &mut FileColumns, end: Offset) {
    let Some(node) = stage.open.pop() else {
        return;
    };
    let byte_end = map_span(stage, columns, end, end).end;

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
    for child in stage.written.drain(node.written..) {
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
    if implied(&columns.topology.implied, node.position) == Implied::No
        && let Some(span) = columns.topology.span.get_mut(at)
    {
        span.end = byte_end.max(span.start);
    }
    stage.cursor = stage.cursor.max(end);
    if stage.open.is_empty() {
        close_segment(stage, columns);
    }
}

/// Open a node in preorder and record its parent-relative ordinal.
fn attach_node(
    stage: &mut Staging,
    columns: &mut FileColumns,
    kind: KindBits,
    field: FieldCode,
    start: Offset,
) {
    let id = position(columns.kind.len());
    if !stage.open.is_empty() {
        stage.written.push(id);
    }
    let ChildPlace { parent, ordinal } = assign_child(stage, columns, id);
    let span = map_span(stage, columns, start, start);
    {
        if columns.topology.by_kind.state == PostingState::Ready {
            invalidate_kind_postings(&mut columns.topology.by_kind);
        }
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
    }
    record_element(stage, columns, id, parent, kind, field);
    stage.open.push(OpenNode {
        position: id,
        next: ChildOrdinal::from(0),
        written: stage.written.len(),
    });
    stage.cursor = stage.cursor.max(start);
}

/// Stage a token until the node prefix of the current segment is complete.
fn pend(
    stage: &mut Staging,
    columns: &mut FileColumns,
    kind: KindBits,
    field: FieldCode,
    start: Offset,
    end: Offset,
) -> Option<Position> {
    let (parent, ordinal, key) = {
        let node = stage.open.last_mut()?;
        let ordinal = node.next;
        node.next = u32::from(ordinal).saturating_add(1).into();
        (node.position, ordinal, position(stage.pending.len()))
    };
    let span = map_span(stage, columns, start, end);
    stage.pending.push(PendingToken {
        kind,
        field,
        parent,
        ordinal,
        span,
    });
    stage.cursor = stage.cursor.max(end);
    Some(key)
}

impl FromIterator<KindBits> for KindsPresent {
    fn from_iter<I>(iter: I) -> Self
    where
        I: IntoIterator<Item = KindBits>,
    {
        let mut set = Self::default();
        let words = &mut set.0;
        for kind in iter {
            let code = usize::from(u16::from(kind));
            let word = code / 64;
            if words.len() <= word {
                words.resize(word + 1, MaskWord::default());
            }
            if let Some(mask) = words.get_mut(word) {
                *mask = MaskWord::from(u64::from(*mask) | (1 << (code % 64)));
            }
        }
        set
    }
}
