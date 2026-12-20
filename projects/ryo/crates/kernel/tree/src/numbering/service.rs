//! Measured parser column operations.
use super::interface::NumberingServicePort;
use super::types::{
    ActiveNode, ChildPlace, OpenNode, PendingToken, Segment, StagedToken, Staging, Structure,
};
use crate::tree_read::constants::{
    SOFT_CAP_DECODED, SOFT_CAP_ELEMENTS, SOFT_CAP_FIELD_BUCKET, SOFT_CAP_SETS, SOFT_CAP_SPARSE,
    SOFT_CAP_TEXT_BYTES,
};
use crate::tree_read::schema::{ImpliedPositions, KindPostings, PostingState, SegmentRange};
use crate::tree_read::types::{
    ChildOrdinal, Element, ElementSets, EmbeddedMapping, FieldCode, FileColumns, FileTreePoint,
    Implied, KindBits, KindsPresent, MaskWord, Presence, Rootedness, SpanBounds, SyntaxAcceptance,
    TokenDemand, TokenProjection, TokenState,
};
use instrumentation::Instruments;
use ryo_table::table::types::{ByteSpan, Count, Offset, Position};
use std::collections::HashMap;
impl Default for Staging {
    fn default() -> Self {
        Self {
            open: Vec::new(),
            written: Vec::new(),
            pending: Vec::new(),
            attachments: HashMap::new(),
            segment: Segment::File,
            segment_start: Position::from(0),
            cursor: Offset::default(),
            mode: Structure::Plain,
        }
    }
}
/// A worker-local measured column operation.
pub(super) struct NumberingService<I> {
    /// Selected measurement kit.
    instruments: I,
    /// Reusable parser staging state owned by this worker.
    staging: Staging,
}
impl<I: Clone> Clone for NumberingService<I> {
    fn clone(&self) -> Self {
        Self {
            instruments: self.instruments.clone(),
            staging: Staging::default(),
        }
    }
}
impl<I: Instruments> NumberingService<I> {
    /// Retain the caller's worker measurements.
    pub(super) fn new(instruments: I) -> Self {
        Self {
            instruments,
            staging: Staging::default(),
        }
    }
    /// Stage event and live tokens in the same segment-local spelling order.
    fn queue(&mut self, columns: &FileColumns, mut token: PendingToken) -> Position {
        let key = position(self.staging.pending.len());
        token.span = self.map_span(columns, token.span.start, token.span.end);
        self.staging.pending.push(token);
        key
    }
    /// Reuse the closed child list as insertion cursors for the mixed child lists.
    fn merge_children(&mut self, columns: &mut FileColumns) -> Option<()> {
        let base = slot(self.staging.segment_start);
        let pending = &self.staging.pending;
        let cursors = &mut self.staging.written;
        let first = columns.kind.len();
        let topology = &mut columns.topology;
        let missing = Position::from(u32::MAX);
        cursors.clear();
        let ranges = topology.child_range.get_mut(base..first)?;
        let existing = ranges
            .iter()
            .map(|range| slot(range.end) - slot(range.start))
            .sum::<usize>();
        let start = topology.children.len().checked_sub(existing)?;
        for token in pending {
            let range = ranges.get_mut(slot(token.parent) - base)?;
            range.end = position(slot(range.end) + 1);
        }
        let mut next = start;
        for range in ranges.iter_mut() {
            let count = slot(range.end) - slot(range.start);
            cursors.push(position(next));
            *range = position(next)..position(next + count);
            next += count;
        }
        topology.children.truncate(start);
        topology.children.resize(next, missing);
        for (index, token) in pending.iter().enumerate() {
            let range = ranges.get(slot(token.parent) - base)?;
            let dest = topology
                .children
                .get_mut(slot(range.start)..slot(range.end))
                .and_then(|slice| slice.get_mut(slot(Position::from(u32::from(token.ordinal)))))?;
            assert_eq!(*dest, missing, "duplicate token ordinal");
            *dest = position(first + index);
        }
        for index in base + 1..first {
            let parent = *topology.parent.get(index)?;
            if parent == position(index) {
                continue;
            }
            let parent = slot(parent).checked_sub(base)?;
            let cursor = cursors.get_mut(parent)?;
            while topology
                .children
                .get(slot(*cursor))
                .is_some_and(|id| *id != missing)
            {
                *cursor = position(slot(*cursor) + 1);
            }
            *topology.children.get_mut(slot(*cursor))? = position(index);
            let range = ranges.get(parent)?;
            *columns.ordinal.get_mut(index)? =
                ChildOrdinal::from(u32::from(*cursor) - u32::from(range.start));
            *cursor = position(slot(*cursor) + 1);
        }
        cursors.clear();
        Some(())
    }
    /// Append the canonical token suffix for either event or live projection.
    fn append_tokens(&mut self, columns: &mut FileColumns) {
        let pending = &mut self.staging.pending;
        let first = columns.kind.len();
        let topology = &mut columns.topology;
        if !pending.is_empty() && topology.by_kind.state == PostingState::Ready {
            invalidate_kind_postings(&mut topology.by_kind);
        }
        let after = first.saturating_add(pending.len());
        columns.kind.extend(pending.iter().map(|row| row.kind));
        columns.field.extend(pending.iter().map(|row| row.field));
        columns
            .ordinal
            .extend(pending.iter().map(|row| row.ordinal));
        topology.parent.extend(pending.iter().map(|row| row.parent));
        topology.span.extend(pending.iter().map(|row| row.span));
        topology
            .child_range
            .resize(after, Position::from(0)..Position::from(0));
        topology
            .subtree_end
            .extend((first..after).map(|index| position(index + 1)));
        let mut decoded_index = 0_usize;
        for (index, token) in pending.drain(..).enumerate() {
            let decoded = if columns
                .decoded
                .pending
                .get(decoded_index)
                .is_some_and(|row| slot(row.key) == index)
            {
                decoded_index += 1;
                Presence::Present
            } else {
                Presence::Absent
            };
            record_span(
                self.staging.segment,
                columns,
                token.kind,
                token.span,
                decoded,
            );
            let id = position(first + index);
            let links = &mut columns.topology;
            // Live projection already placed these IDs while merging mixed siblings.
            if columns.tokens == TokenState::Materialized
                && let Some(range) = links.child_range.get(slot(token.parent))
                && let Some(place) = links.children.get_mut(
                    slot(range.start)
                        .saturating_add(slot(Position::from(u32::from(token.ordinal)))),
                )
            {
                *place = id;
            }
            record_element(
                self.staging.mode,
                columns,
                id,
                token.parent,
                token.kind,
                token.field,
            );
        }
        flush_decoded_tokens(columns, first);
    }
    /// Map embedded coordinates into the outer file.
    fn map_span(&self, columns: &FileColumns, start: Offset, end: Offset) -> ByteSpan {
        match self.staging.segment {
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
                Element::from((columns, host)).span
            }
        }
    }
}
/// Fold each final mapped range once, independently of when a reader asks for it.
fn record_span(
    segment: Segment,
    columns: &mut FileColumns,
    kind: KindBits,
    span: ByteSpan,
    decoded: Presence,
) {
    columns.invalid = None;
    let index = usize::from(u16::from(kind));
    if columns.bounds.len() <= index {
        columns.bounds.resize(index + 1, SpanBounds::default());
    }
    let Some(bounds) = columns.bounds.get_mut(index) else {
        return;
    };
    let end = u64::from(u32::from(span.end));
    let text = if decoded == Presence::Present {
        0
    } else if span.start > span.end {
        u64::MAX
    } else {
        end
    };
    let places = if span == ByteSpan::NO_SPAN {
        0
    } else {
        end.max(u64::from(u32::from(span.start)))
    };
    bounds.whole_text = bounds.whole_text.max(text);
    bounds.whole_places = bounds.whole_places.max(places);
    if segment == Segment::File {
        bounds.own_text = bounds.own_text.max(text);
        bounds.own_places = bounds.own_places.max(places);
    }
}
/// Record preorder and structural summaries.
fn record_element(
    mode: Structure,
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
    if mode == Structure::Plain {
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
impl<I: Instruments> NumberingServicePort for NumberingService<I> {
    fn attach(
        &mut self,
        columns: &mut FileColumns,
        kind: KindBits,
        field: FieldCode,
        start: Offset,
    ) {
        let id = position(columns.kind.len());
        if !self.staging.open.is_empty() {
            self.staging.written.push(id);
        }
        let ChildPlace { parent, ordinal } = if let Some(node) = self.staging.open.last_mut() {
            let ordinal = node.next;
            node.next = ChildOrdinal::from(u32::from(ordinal).saturating_add(1));
            ChildPlace {
                parent: node.position,
                ordinal,
            }
        } else {
            match self.staging.segment {
                Segment::File => ChildPlace {
                    parent: id,
                    ordinal: ChildOrdinal::from(0),
                },
                Segment::Embedded(host, _) => {
                    let next = self.staging.attachments.entry(host).or_insert_with(|| {
                        let count = Element::from((&*columns, host)).children.len();
                        ChildOrdinal::from(u32::try_from(count).unwrap_or(u32::MAX))
                    });
                    let ordinal = *next;
                    *next = ChildOrdinal::from(u32::from(ordinal).saturating_add(1));
                    ChildPlace {
                        parent: host,
                        ordinal,
                    }
                }
            }
        };
        let span = self.map_span(columns, start, start);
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
        record_element(self.staging.mode, columns, id, parent, kind, field);
        self.staging.open.push(OpenNode {
            position: id,
            next: ChildOrdinal::from(0),
            written: self.staging.written.len(),
        });
        self.staging.cursor = self.staging.cursor.max(start);
    }
    fn close(&mut self, columns: &mut FileColumns, end: Offset) {
        let Some(node) = self.staging.open.pop() else {
            return;
        };
        let byte_end = self.map_span(columns, end, end).end;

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
        for child in self.staging.written.drain(node.written..) {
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
        if let (Some(&kind), Some(&span)) = (columns.kind.get(at), columns.topology.span.get(at)) {
            record_span(self.staging.segment, columns, kind, span, Presence::Absent);
        }
        self.staging.cursor = self.staging.cursor.max(end);
        if !self.staging.open.is_empty() {
            return;
        }
        let first = columns.kind.len();
        if self.staging.segment == Segment::File {
            columns.topology.nodes = Count::from(first);
        }
        if columns.tokens == TokenState::Materialized {
            self.append_tokens(columns);
        }
        let segment_end = position(columns.kind.len());
        if let Segment::Embedded(host, _) = self.staging.segment {
            columns.segments.push(SegmentRange {
                host,
                root: self.staging.segment_start,
                end: segment_end,
                tokens: position(first),
            });
        }
        if columns.tokens == TokenState::Materialized {
            self.staging.segment = Segment::File;
            self.staging.segment_start = segment_end;
        }
    }
    fn project(&mut self, columns: &FileColumns, token: TokenProjection<'_>) -> Position {
        assert!(
            self.staging.open.is_empty()
                && token.parent >= self.staging.segment_start
                && slot(token.parent) < columns.kind.len(),
            "token parent outside closed segment"
        );
        let pending = PendingToken {
            kind: token.kind,
            field: token.field,
            parent: token.parent,
            ordinal: token.ordinal,
            span: token.span,
        };
        self.queue(columns, pending)
    }
    fn fill_tokens(&mut self, columns: &mut FileColumns) {
        if !self.staging.pending.is_empty() {
            assert!(
                self.merge_children(columns).is_some(),
                "invalid segment parent or token ordinal"
            );
            self.append_tokens(columns);
        }
        let end = position(columns.kind.len());
        if let Segment::Embedded(..) = self.staging.segment
            && let Some(segment) = columns.segments.last_mut()
        {
            segment.end = end;
        }
        columns.tokens = TokenState::Materialized;
        self.staging.segment = Segment::File;
        self.staging.segment_start = end;
    }
    fn stage(
        &mut self,
        columns: &mut FileColumns,
        kind: KindBits,
        field: FieldCode,
        start: Offset,
        end: Offset,
    ) -> StagedToken {
        let Some(node) = self.staging.open.last_mut() else {
            return StagedToken::Outside;
        };
        self.staging.cursor = self.staging.cursor.max(end);
        if columns.tokens == TokenState::Deferred {
            return StagedToken::Outside;
        }
        let ordinal = node.next;
        node.next = u32::from(ordinal).saturating_add(1).into();
        let parent = node.position;
        let pending = PendingToken {
            kind,
            field,
            parent,
            ordinal,
            span: ByteSpan { start, end },
        };
        StagedToken::Pending(self.queue(columns, pending))
    }
    fn reset(&mut self, columns: &mut FileColumns) {
        reset_columns(columns);
        self.staging.open.clear();
        self.staging.pending.clear();
        self.staging.attachments.clear();
        self.staging.written.clear();
        self.staging.segment = Segment::File;
        self.staging.cursor = Offset::default();
        self.staging.segment_start = Position::from(0);
        self.staging.mode = Structure::Plain;
    }
    fn enable_structure(&mut self) {
        self.staging.mode = Structure::Structured;
    }
    fn begin_embedded(&mut self, host: Position, mapping: EmbeddedMapping, root: Position) {
        self.staging.segment = Segment::Embedded(host, mapping);
        self.staging.segment_start = root;
    }
    fn open_node(&self) -> ActiveNode {
        self.staging
            .open
            .last()
            .map_or(ActiveNode::Closed, |node| ActiveNode::Open(node.position))
    }
    fn cursor(&self) -> Offset {
        self.staging.cursor
    }
    fn embedded(&self) -> Presence {
        match self.staging.segment {
            Segment::File => Presence::Absent,
            Segment::Embedded(..) => Presence::Present,
        }
    }
    fn trim(&mut self, columns: &mut FileColumns) {
        self.reset(columns);
        self.staging.open.shrink_to(SOFT_CAP_ELEMENTS);
        self.staging.pending.shrink_to(SOFT_CAP_ELEMENTS);
        self.staging.attachments.shrink_to(SOFT_CAP_SPARSE);
        self.staging.written.shrink_to(SOFT_CAP_ELEMENTS);
        let elem_cap = Count::from(SOFT_CAP_ELEMENTS);
        let field_cap = Count::from(SOFT_CAP_FIELD_BUCKET);
        let decoded_cap = Count::from(SOFT_CAP_DECODED);
        let sparse_cap = Count::from(SOFT_CAP_SPARSE);
        let sets_cap = Count::from(SOFT_CAP_SETS);
        shrink_vec(&mut columns.bounds, sparse_cap);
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
                let index = usize::try_from(bit).ok()?;
                let raw = word.checked_mul(64)?.checked_add(index)?;
                u16::try_from(raw).ok().map(KindBits::from)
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

    fn publish(&mut self, columns: &mut FileColumns) -> Count {
        while !self.staging.open.is_empty() {
            let cursor = self.staging.cursor;
            self.close(columns, cursor);
        }
        debug_assert!(
            self.staging.pending.is_empty(),
            "closing every open node flushes all pending tokens"
        );

        if columns.topology.by_kind.state != PostingState::Ready {
            self.instruments
                .measure(FileTreePoint::Postings.into(), || {
                    build_kind_postings(columns);
                });
        }
        columns.topology.by_kind.positions.len().into()
    }
}
/// Shift pending decoded token keys past the segment's node prefix and merge them into ready records.
fn flush_decoded_tokens(columns: &mut FileColumns, first: StorageIndex) {
    let decoded = &mut columns.decoded;
    for record in &mut decoded.pending {
        record.key = position(first.saturating_add(slot(record.key)));
    }
    if decoded.ready.is_empty() {
        std::mem::swap(&mut decoded.ready, &mut decoded.pending);
    } else {
        decoded.ready.append(&mut decoded.pending);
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
    let max_kind = columns.kind.iter().max().copied().unwrap_or_default();
    let offset_len = usize::from(u16::from(max_kind)) + 2;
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

/// The parser records inferred positions in ascending order.
fn implied(positions: &ImpliedPositions, at: Position) -> Implied {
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

/// Clear all per-file columns and lazy indexes while preserving existing buffer capacities.
fn reset_columns(columns: &mut FileColumns) {
    columns.demand = TokenDemand::WithTokens;
    columns.tokens = TokenState::Materialized;
    columns.source_length = Count::default();
    columns.invalid = None;
    columns.bounds.clear();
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

impl FromIterator<KindBits> for KindsPresent {
    fn from_iter<I>(iter: I) -> Self
    where
        I: IntoIterator<Item = KindBits>,
    {
        let mut set = Self::default();
        for kind in iter {
            let code = u16::from(kind);
            let word = usize::from(code / 64);
            if set.0.len() <= word {
                set.0.resize(word + 1, MaskWord::default());
            }
            mark(&mut set.0, code);
        }
        set
    }
}
