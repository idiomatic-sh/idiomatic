//! Measured parser column operations.
mod postings;

use self::postings::{
    build_kind_postings, flush_decoded_tokens, implied, invalidate_kind_postings, list, mark,
    position, reset_columns, slot,
};
use super::interface::NumberingServicePort;
use super::types::{
    ActiveNode, ChildPlace, MergeFault, OpenNode, PendingToken, Segment, StagedToken, Staging,
    Structure,
};
use crate::tree_read::constants::{
    SOFT_CAP_DECODED, SOFT_CAP_ELEMENTS, SOFT_CAP_FIELD_BUCKET, SOFT_CAP_SETS, SOFT_CAP_SPARSE,
    SOFT_CAP_TEXT_BYTES,
};
use crate::tree_read::schema::{PostingState, SegmentRange};
use crate::tree_read::types::{
    CachedSpanBits, ChildOrdinal, Element, ElementSets, EmbeddedMapping, FieldCode, FieldSet,
    FileColumns, FileTreePoint, Implied, KindBits, KindSet, KindsPresent, MaskWord, Presence,
    Rootedness, SpanBounds, TokenProjection, TokenState,
};
use instrumentation::Instruments;
use rustc_hash::FxHashMap;
use ryo_table::table::types::{ByteSpan, Count, Offset, Position};
impl Staging {
    /// Initialize empty worker-local numbering staging buffers.
    fn empty() -> Self {
        Self {
            open: Vec::new(),
            written: Vec::new(),
            pending: Vec::new(),
            attachments: FxHashMap::default(),
            segment: Segment::File,
            segment_start: Position::from(0),
            cursor: Offset::from(0),
            mode: Structure::Plain,
        }
    }
    /// Stage event and live tokens in the same segment-local spelling order.
    fn queue(&mut self, columns: &FileColumns, mut token: PendingToken) -> Position {
        if self.pending.capacity() == 0 {
            self.pending.reserve(64);
        }
        let key = position(self.pending.len());
        token.span = map_span(self.segment, columns, token.span.start, token.span.end);
        self.pending.push(token);
        key
    }

    /// Reuse the closed child list as insertion cursors for the mixed child lists.
    fn merge_children(&mut self, columns: &mut FileColumns) -> Result<(), MergeFault> {
        let base = slot(self.segment_start);
        let first = columns.kind.len();
        let topology = &mut columns.topology;
        let missing = Position::from(u32::MAX);
        self.written.clear();
        let ranges = topology
            .child_range
            .get_mut(base..first)
            .ok_or(MergeFault)?;
        let existing = ranges
            .iter()
            .map(|range| slot(range.end) - slot(range.start))
            .sum::<usize>();
        let start = topology
            .children
            .len()
            .checked_sub(existing)
            .ok_or(MergeFault)?;
        for token in &self.pending {
            let range = ranges
                .get_mut(slot(token.parent) - base)
                .ok_or(MergeFault)?;
            range.end = position(slot(range.end) + 1);
        }
        let mut next = start;
        self.written.reserve(ranges.len());
        for range in ranges.iter_mut() {
            let count = slot(range.end) - slot(range.start);
            self.written.push(position(next));
            *range = position(next)..position(next + count);
            next += count;
        }
        topology.children.truncate(start);
        topology.children.resize(next, missing);
        for (index, token) in self.pending.iter().enumerate() {
            let range = ranges.get(slot(token.parent) - base).ok_or(MergeFault)?;
            let dest = topology
                .children
                .get_mut(slot(range.start)..slot(range.end))
                .and_then(|slice| slice.get_mut(slot(Position::from(u32::from(token.ordinal)))))
                .ok_or(MergeFault)?;
            assert_eq!(*dest, missing, "duplicate token ordinal");
            *dest = position(first + index);
        }
        for index in base + 1..first {
            let parent = *topology.parent.get(index).ok_or(MergeFault)?;
            if parent == position(index) {
                continue;
            }
            let parent = slot(parent).checked_sub(base).ok_or(MergeFault)?;
            let cursor = self.written.get_mut(parent).ok_or(MergeFault)?;
            *cursor = advance_to_missing(&topology.children, *cursor, missing);
            *topology.children.get_mut(slot(*cursor)).ok_or(MergeFault)? = position(index);
            let range = ranges.get(parent).ok_or(MergeFault)?;
            *columns.ordinal.get_mut(index).ok_or(MergeFault)? =
                ChildOrdinal::from(u32::from(*cursor) - u32::from(range.start));
            *cursor = position(slot(*cursor) + 1);
        }
        self.written.clear();
        if self.written.capacity() > SOFT_CAP_ELEMENTS {
            self.written.shrink_to(SOFT_CAP_ELEMENTS);
        }
        Ok(())
    }

    /// Append the canonical token suffix for either event or live projection.
    fn append_tokens(&mut self, columns: &mut FileColumns) {
        let first = columns.kind.len();
        let topology = &mut columns.topology;
        if !self.pending.is_empty() && topology.by_kind.state == PostingState::Ready {
            invalidate_kind_postings(&mut topology.by_kind);
        }
        let after = first.saturating_add(self.pending.len());
        if self.mode != Structure::Plain {
            columns.sets.reserve(self.pending.len());
            topology
                .enclosing
                .iter_mut()
                .for_each(|ancestors| ancestors.reserve(self.pending.len()));
        }
        columns.kind.extend(self.pending.iter().map(|row| row.kind));
        columns
            .field
            .extend(self.pending.iter().map(|row| row.field));
        columns
            .ordinal
            .extend(self.pending.iter().map(|row| row.ordinal));
        topology
            .parent
            .extend(self.pending.iter().map(|row| row.parent));
        topology
            .span
            .extend(self.pending.iter().map(|row| row.span));
        topology
            .child_range
            .resize(after, Position::from(0)..Position::from(0));
        topology
            .subtree_end
            .extend((first..after).map(|index| position(index + 1)));
        let segment = self.segment;
        let mode = self.mode;
        let mut decoded_index = 0_usize;
        for (index, token) in self.pending.drain(..).enumerate() {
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
            Self::record_span(segment, columns, token.kind, token.span, decoded);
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
            Self::record_element(mode, columns, id, token.parent, token.kind, token.field);
        }
        flush_decoded_tokens(columns, first);
    }

    /// Fold each final mapped range once, independently of when a reader asks for it.
    fn record_span(
        segment: Segment,
        columns: &mut FileColumns,
        kind: KindBits,
        span: ByteSpan,
        decoded: Presence,
    ) {
        columns.invalid = CachedSpanBits::Uncomputed;
        let index = usize::from(u16::from(kind));
        if columns.bounds.len() <= index {
            columns.bounds.resize(index + 1, SpanBounds::empty());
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
        let parent_kind = match columns.kind.get(slot(parent)) {
            Some(&value) => value,
            None => KindBits::ZERO,
        };
        columns.sets.push(ElementSets {
            child_kinds: KindSet::EMPTY,
            child_fields: FieldSet::EMPTY,
            parent_kind,
            root,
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
                match ancestors.get(slot(parent)) {
                    Some(&value) => value,
                    None => absent,
                }
            };
            ancestors.push(ancestor);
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
            staging: Staging::empty(),
        }
    }
}
impl<I: Instruments> NumberingService<I> {
    /// Retain the caller's worker measurements.
    pub(super) fn new(instruments: I) -> Self {
        Self {
            instruments,
            staging: Staging::empty(),
        }
    }
}
/// Advance a monotonic parent child cursor past already-placed token slots.
fn advance_to_missing(children: &[Position], mut cursor: Position, missing: Position) -> Position {
    while children.get(slot(cursor)).is_some_and(|id| *id != missing) {
        cursor = position(slot(cursor) + 1);
    }
    cursor
}

/// Map embedded coordinates into the outer file.
fn map_span(segment: Segment, columns: &FileColumns, start: Offset, end: Offset) -> ByteSpan {
    match segment {
        Segment::File => ByteSpan { start, end },
        Segment::Embedded(_, EmbeddedMapping::Exact(base)) => {
            let translate =
                |offset| Offset::from(u32::from(base).saturating_add(u32::from(offset)));
            ByteSpan {
                start: translate(start),
                end: translate(end),
            }
        }
        Segment::Embedded(host, EmbeddedMapping::WholeHost) => Element::from((columns, host)).span,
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
        let span = map_span(self.staging.segment, columns, start, start);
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
        Staging::record_element(self.staging.mode, columns, id, parent, kind, field);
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
        let byte_end = map_span(self.staging.segment, columns, end, end).end;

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
            Staging::record_span(self.staging.segment, columns, kind, span, Presence::Absent);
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
            self.staging.append_tokens(columns);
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
        let state = &mut self.staging;
        assert!(
            state.open.is_empty()
                && token.parent >= state.segment_start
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
        state.queue(columns, pending)
    }
    fn fill_tokens(&mut self, columns: &mut FileColumns) {
        let state = &mut self.staging;
        if !state.pending.is_empty() {
            let merged = state.merge_children(columns);
            assert!(
                matches!(merged, Ok(())),
                "invalid segment parent or token ordinal"
            );
            state.append_tokens(columns);
        }
        let end = position(columns.kind.len());
        if let Segment::Embedded(..) = state.segment
            && let Some(segment) = columns.segments.last_mut()
        {
            segment.end = end;
        }
        columns.tokens = TokenState::Materialized;
        state.segment = Segment::File;
        state.segment_start = end;
    }
    fn stage(
        &mut self,
        columns: &mut FileColumns,
        kind: KindBits,
        field: FieldCode,
        start: Offset,
        end: Offset,
    ) -> StagedToken {
        let state = &mut self.staging;
        let Some(node) = state.open.last_mut() else {
            return StagedToken::Outside;
        };
        state.cursor = state.cursor.max(end);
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
        StagedToken::Pending(state.queue(columns, pending))
    }
    fn reset(&mut self, columns: &mut FileColumns) {
        reset_columns(columns);
        self.staging.open.clear();
        if self.staging.open.capacity() > SOFT_CAP_ELEMENTS {
            self.staging.open.shrink_to(SOFT_CAP_ELEMENTS);
        }
        self.staging.pending.clear();
        if self.staging.pending.capacity() > SOFT_CAP_ELEMENTS {
            self.staging.pending.shrink_to(SOFT_CAP_ELEMENTS);
        }
        self.staging.attachments.clear();
        if self.staging.attachments.capacity() > SOFT_CAP_SPARSE {
            self.staging.attachments.shrink_to(SOFT_CAP_SPARSE);
        }
        self.staging.written.clear();
        if self.staging.written.capacity() > SOFT_CAP_ELEMENTS {
            self.staging.written.shrink_to(SOFT_CAP_ELEMENTS);
        }
        self.staging.segment = Segment::File;
        self.staging.cursor = Offset::from(0);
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
        columns.bounds.shrink_to(SOFT_CAP_SPARSE);
        columns.kind.shrink_to(SOFT_CAP_ELEMENTS);
        columns.field.shrink_to(SOFT_CAP_ELEMENTS);
        columns.ordinal.shrink_to(SOFT_CAP_ELEMENTS);
        let topology = &mut columns.topology;
        topology.parent.shrink_to(SOFT_CAP_ELEMENTS);
        topology.span.shrink_to(SOFT_CAP_ELEMENTS);
        topology.subtree_end.shrink_to(SOFT_CAP_ELEMENTS);
        topology.child_range.shrink_to(SOFT_CAP_ELEMENTS);
        topology.children.shrink_to(SOFT_CAP_ELEMENTS);
        topology.by_kind.positions.shrink_to(SOFT_CAP_ELEMENTS);
        topology.implied.previous.shrink_to(SOFT_CAP_SPARSE);
        for bucket in &mut topology.by_field {
            bucket.shrink_to(SOFT_CAP_FIELD_BUCKET);
        }
        for bucket in &mut topology.enclosing {
            bucket.shrink_to(SOFT_CAP_ELEMENTS);
        }
        columns.decoded.ready.shrink_to(SOFT_CAP_DECODED);
        columns.decoded.pending.shrink_to(SOFT_CAP_DECODED);
        columns.properties.shrink_to(SOFT_CAP_SPARSE);
        columns.texts.shrink_to(SOFT_CAP_TEXT_BYTES);
        columns.diagnostics.shrink_to(SOFT_CAP_SPARSE);
        columns.segments.shrink_to(SOFT_CAP_SPARSE);
        columns.sets.shrink_to(SOFT_CAP_SETS);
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
                let Ok(code) = u16::try_from(raw) else {
                    return None;
                };
                Some(KindBits::from(code))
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

impl FromIterator<KindBits> for KindsPresent {
    fn from_iter<I>(iter: I) -> Self
    where
        I: IntoIterator<Item = KindBits>,
    {
        let mut set = Self::empty();
        for kind in iter {
            let code = u16::from(kind);
            let word = usize::from(code / 64);
            if set.0.len() <= word {
                set.0.resize(word + 1, MaskWord::ZERO);
            }
            mark(&mut set.0, code);
        }
        set
    }
}
