//! Fill the reusable columns, assign node positions first and resolve queued token positions on closing each segment.

use super::constants::{
    SOFT_CAP_DECODED, SOFT_CAP_ELEMENTS, SOFT_CAP_FIELD_BUCKET, SOFT_CAP_SETS, SOFT_CAP_SPARSE,
    SOFT_CAP_TEXT_BYTES, UNSPECIFIED,
};
use super::interface::{TreePublication, TreeWrite, TreeWriteServicePort};
use super::types::{Completion, FileTreeWriter, OpenNode, PendingToken, Segment, Structure};

use crate::numbering::{interface::Numbering as _, service::list};
use crate::tree_read::schema::{KindPostings, PostingState, SegmentRange, Spelling, TextRecord};
use crate::tree_read::service::{position, slot};
use crate::tree_read::types::{
    ChildOrdinal, DiagnosticMetadata, DiagnosticPhase, EmbeddedRoot, EmbeddedText, FieldCode,
    FileTree, KindBits, KindSet, MaskWord, PropertyId, PropertyKey, ReportRecord, SyntaxAcceptance,
    TreeImpact,
};
use instrumentation::Instruments;
use ryo_table::row_lookup::interface::RowLookupServicePort;
use ryo_table::table::types::{ByteSpan, Count, NameText, Offset, Position};
use std::fmt::{self, Write as _};

/// Owned buffer for one file’s decoded text.
type TextArena = String;
/// Byte offset within the arena.
type ByteIndex = usize;

/// Append one spelling to the file text arena and return its byte range.
fn append_text(arena: &mut TextArena, text: Spelling<'_>) -> std::ops::Range<ByteIndex> {
    let start = arena.len();
    arena.push_str(text);
    start..arena.len()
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

impl<I: Instruments, L: RowLookupServicePort> TreeWrite for FileTreeWriter<'_, I, L> {
    fn enter_node(&mut self, kind: KindBits, field: FieldCode, start: Offset) {
        self.attach_node(kind, field, start);
    }
    fn enter_implied_node(&mut self, kind: KindBits, field: FieldCode) {
        let id = position(self.tree.columns.kind.len());
        let cursor = self.cursor;
        self.attach_node(kind, field, cursor);
        let implied = &mut self.tree.columns.topology.implied;
        if let Some(previous) = implied.latest.replace(id) {
            implied.previous.push(previous);
        }
    }
    fn enter_unlocated_node(&mut self, kind: KindBits, field: FieldCode) {
        self.enter_implied_node(kind, field);
        if let Some(span) = self.tree.columns.topology.span.last_mut() {
            *span = ByteSpan::NO_SPAN;
        }
    }
    fn leave_node(&mut self, end: Offset) {
        self.resume();
        self.close_node(end);
    }
    fn token(&mut self, kind: KindBits, field: FieldCode, start: Offset, end: Offset) {
        let pending = self.pend(kind, field, start, end);
        if let Segment::Embedded(..) = self.segment
            && let Some(key) = pending
        {
            let from = usize::try_from(u32::from(start)).unwrap_or(usize::MAX);
            let to = usize::try_from(u32::from(end)).unwrap_or(usize::MAX);
            if from <= to && to <= self.logical.len() {
                // The historical byte reader records an empty spelling for an
                // existing range that splits a character. An absent range has no record.
                let text = self.logical.get(from..to).unwrap_or_default();
                let columns = &mut self.tree.columns;
                let text = append_text(&mut columns.texts, text);
                columns.decoded.pending.push(TextRecord { key, text });
            }
        }
    }
    fn decoded_token(
        &mut self,
        kind: KindBits,
        field: FieldCode,
        start: Offset,
        end: Offset,
        text: NameText<'_>,
    ) {
        if let Some(key) = self.pend(kind, field, start, end) {
            let columns = &mut self.tree.columns;
            let text = append_text(&mut columns.texts, <&str>::from(text));
            columns.decoded.pending.push(TextRecord { key, text });
        }
    }
    fn node_property(&mut self, property: PropertyId, text: NameText<'_>) {
        let wrote = self.node_property_fmt(property, format_args!("{}", <&str>::from(text)));
        debug_assert!(wrote.is_ok(), "appending literal parser text cannot fail");
    }
    fn node_property_fmt(&mut self, property: PropertyId, text: fmt::Arguments<'_>) -> fmt::Result {
        let Some(node) = self.open.last() else {
            return Ok(());
        };
        let element = node.position;
        let columns = &mut self.tree.columns;
        let checkpoint = columns.texts.len();
        if let Err(error) = columns.texts.write_fmt(text) {
            columns.texts.truncate(checkpoint);
            return Err(error);
        }
        let key = PropertyKey { element, property };
        let record = TextRecord {
            key,
            text: checkpoint..columns.texts.len(),
        };
        match columns
            .properties
            .binary_search_by_key(&key, |existing| existing.key)
        {
            Ok(idx) => {
                if let Some(existing) = columns.properties.get_mut(idx) {
                    *existing = record;
                }
            }
            Err(idx) => columns.properties.insert(idx, record),
        }
        Ok(())
    }
    fn diagnose(&mut self, start: Offset, end: Offset, message: NameText<'_>) {
        self.diagnose_with_metadata(
            start,
            end,
            message,
            DiagnosticMetadata {
                phase: DiagnosticPhase::Parse,
                impact: TreeImpact::Incomplete,
                code: UNSPECIFIED,
            },
        );
    }
    fn diagnose_with_metadata(
        &mut self,
        start: Offset,
        end: Offset,
        message: NameText<'_>,
        metadata: DiagnosticMetadata,
    ) {
        let columns = &mut self.tree.columns;
        let text = append_text(&mut columns.texts, <&str>::from(message));
        columns.diagnostics.push(TextRecord {
            key: ReportRecord {
                span: ByteSpan { start, end },
                metadata,
            },
            text,
        });
    }
    fn set_syntax_acceptance(&mut self, acceptance: SyntaxAcceptance) {
        self.tree.columns.acceptance = acceptance;
    }
    fn embed(&mut self, host: Position, text: EmbeddedText<'_>) -> EmbeddedRoot {
        debug_assert!(
            self.open.is_empty(),
            "an embedded segment starts after its host closes"
        );
        let root = position(self.tree.columns.kind.len());
        self.segment = Segment::Embedded(host, text.mapping);
        self.segment_start = root;
        self.logical.clear();
        self.logical.push_str(<&str>::from(text.text));
        EmbeddedRoot(root)
    }
}

impl<I, L> fmt::Debug for FileTreeWriter<'_, I, L> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple(std::any::type_name::<Self>())
            .field(&self.tree)
            .field(&self.open.len())
            .field(&self.pending.len())
            .finish()
    }
}

impl<I: Instruments, L: RowLookupServicePort> FileTree<I, L> {
    /// Recycle any populated lookup and attached-tree indexes before writing.
    fn invalidate(&mut self) {
        let columns = &mut self.columns;
        let builder = self
            .builder
            .get_mut()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(index) = columns.topology.by_start.take() {
            let _retained = builder.give_back(index);
        }
        if let Some(index) = columns.topology.by_end.take() {
            let _retained = builder.give_back(index);
        }
        drop(columns.topology.attached.take());
        drop(columns.roots.take());
    }

    /// Clear all per-file columns and lazy indexes while preserving existing buffer capacities.
    fn reset_columns(&mut self) {
        self.invalidate();
        let columns = &mut self.columns;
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
}

impl<I: Instruments, L: RowLookupServicePort> FileTreeWriter<'_, I, L> {
    /// Append the segment's column blocks, repair its child links and publish decoded text.
    fn close_segment(&mut self) {
        let first = self.tree.columns.kind.len();
        if self.segment == Segment::File {
            self.tree.columns.topology.nodes = Count::from(first);
        }
        let mut pending = std::mem::take(&mut self.pending);
        let columns = &mut self.tree.columns;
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
            let topology = &mut self.tree.columns.topology;
            if let Some(range) = topology.child_range.get(slot(token.parent))
                && let Some(place) = topology.children.get_mut(
                    slot(range.start)
                        .saturating_add(slot(Position::from(u32::from(token.ordinal)))),
                )
            {
                *place = id;
            }
            self.record_element(id, token.parent, token.kind, token.field);
        }
        self.pending = pending;
        let decoded = &mut self.tree.columns.decoded;
        for record in &mut decoded.pending {
            record.key = position(first.saturating_add(slot(record.key)));
        }
        if decoded.ready.is_empty() {
            std::mem::swap(&mut decoded.ready, &mut decoded.pending);
        } else {
            decoded.ready.append(&mut decoded.pending);
        }
        let segment_end = position(self.tree.columns.kind.len());
        if let Segment::Embedded(host, _) = self.segment {
            self.tree.columns.segments.push(SegmentRange {
                host,
                root: self.segment_start,
                end: segment_end,
                tokens: position(first),
            });
        }
        self.segment = Segment::File;
        self.segment_start = segment_end;
    }

    /// Finish the current node’s ordered children and source byte extent.
    fn close_node(&mut self, end: Offset) {
        let Some(node) = self.open.pop() else {
            return;
        };
        let byte_end = self.map_span(end, end).end;
        let columns = &mut self.tree.columns;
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
        for child in self.written.drain(node.written..) {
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
        self.cursor = self.cursor.max(end);
        if self.open.is_empty() {
            self.close_segment();
        }
    }

    /// Exclusive writer access prevents publishing a probe until a reader has seen the columns.
    fn resume(&mut self) {
        if self.state == Completion::Finished {
            self.tree.invalidate();
            self.state = Completion::Open;
        }
    }

    /// Open a node in preorder and record its parent-relative ordinal.
    fn attach_node(&mut self, kind: KindBits, field: FieldCode, start: Offset) {
        self.resume();
        let id = position(self.tree.columns.kind.len());
        if !self.open.is_empty() {
            self.written.push(id);
        }
        let crate::numbering::interface::ChildPlace { parent, ordinal } = self.assign_child(id);
        let span = self.map_span(start, start);
        {
            let columns = &mut self.tree.columns;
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
        self.record_element(id, parent, kind, field);
        self.open.push(OpenNode {
            position: id,
            next: ChildOrdinal::from(0),
            written: self.written.len(),
        });
        self.cursor = self.cursor.max(start);
    }

    /// Stage a token until the node prefix of the current segment is complete.
    fn pend(
        &mut self,
        kind: KindBits,
        field: FieldCode,
        start: Offset,
        end: Offset,
    ) -> Option<Position> {
        let (parent, ordinal, key) = {
            let node = self.open.last_mut()?;
            let ordinal = node.next;
            node.next = u32::from(ordinal).saturating_add(1).into();
            (node.position, ordinal, position(self.pending.len()))
        };
        let span = self.map_span(start, end);
        self.pending.push(PendingToken {
            kind,
            field,
            parent,
            ordinal,
            span,
        });
        self.cursor = self.cursor.max(end);
        Some(key)
    }
}

impl<I: Instruments, L: RowLookupServicePort> TreeWriteServicePort<I, L> for FileTree<I, L> {
    fn clear(&mut self) {
        let elem_cap = Count::from(SOFT_CAP_ELEMENTS);
        let field_cap = Count::from(SOFT_CAP_FIELD_BUCKET);
        let decoded_cap = Count::from(SOFT_CAP_DECODED);
        let sparse_cap = Count::from(SOFT_CAP_SPARSE);
        let sets_cap = Count::from(SOFT_CAP_SETS);
        let oversized_tree = self.columns.kind.capacity() > SOFT_CAP_ELEMENTS;
        self.reset_columns();
        let columns = &mut self.columns;
        if oversized_tree {
            *self
                .builder
                .get_mut()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = self.indexes.clone();
        }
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
    fn writer(&mut self, kinds: Count) -> FileTreeWriter<'_, I, L> {
        self.reset_columns();
        let decoded = &mut self.columns.decoded;
        // Reuse last file's actual text record storage during this parse.
        if decoded.ready.capacity() > decoded.pending.capacity() {
            std::mem::swap(&mut decoded.ready, &mut decoded.pending);
        }
        FileTreeWriter {
            tree: self,
            kinds,
            open: Vec::new(),
            written: Vec::new(),
            pending: Vec::new(),
            segment: Segment::File,
            segment_start: Position::from(0),
            cursor: Offset::from(0),
            state: Completion::Open,
            logical: String::new(),
            mode: Structure::Plain,
        }
    }
    fn structured_writer(&mut self, kinds: Count, sets: &[KindSet]) -> FileTreeWriter<'_, I, L> {
        let mut writer_state = self.writer(kinds);
        writer_state.mode = Structure::Structured;
        let columns = &mut writer_state.tree.columns;
        columns.enclosing_sets.extend_from_slice(sets);
        if columns.topology.enclosing.len() < sets.len() {
            columns.topology.enclosing.resize_with(sets.len(), Vec::new);
        }
        writer_state
    }
}

impl<I: Instruments, L: RowLookupServicePort> TreePublication<I, L> for FileTreeWriter<'_, I, L> {
    fn finished(&mut self) -> &FileTree<I, L> {
        if self.state == Completion::Open {
            while !self.open.is_empty() {
                let cursor = self.cursor;
                self.close_node(cursor);
            }
            if !self.pending.is_empty() {
                self.close_segment();
            }
            self.publish_postings();
            let columns = &mut self.tree.columns;
            let publish = || {
                let width = usize::from(self.kinds).max(
                    columns
                        .topology
                        .by_kind
                        .offsets
                        .len()
                        .saturating_sub(1_usize),
                );
                let present = &mut columns.present.0;
                present.clear();
                present.resize(width.div_ceil(64_usize), MaskWord::default());
                for (kind_code, bounds) in columns
                    .topology
                    .by_kind
                    .offsets
                    .windows(2_usize)
                    .enumerate()
                {
                    if let &[start, end] = bounds
                        && end > start
                        && let Some(mask) = present.get_mut(kind_code / 64_usize)
                    {
                        *mask =
                            MaskWord::from(u64::from(*mask) | (1_u64 << (kind_code % 64_usize)));
                    }
                }
            };
            self.tree.instruments.measure(
                crate::tree_read::types::FileTreePoint::Present.into(),
                publish,
            );
            self.state = Completion::Finished;
        }
        self.tree
    }
    fn classify_written_fields(
        &mut self,
        classify: impl Fn(&FileTree<I, L>, Position) -> FieldCode,
    ) {
        if self.state == Completion::Finished {
            return;
        }
        while !self.open.is_empty() {
            let cursor = self.cursor;
            self.close_node(cursor);
        }
        if !self.pending.is_empty() {
            self.close_segment();
        }
        self.publish_postings();
        let mut fields = std::mem::take(&mut self.tree.columns.field);
        self.tree
            .columns
            .topology
            .by_field
            .iter_mut()
            .for_each(Vec::clear);
        for (index, role) in fields.iter_mut().enumerate() {
            let id = position(index);
            let field = classify(self.tree, id);
            self.tree.invalidate();
            let columns = &mut self.tree.columns;
            *role = field;
            list(
                &mut columns.topology.by_field,
                usize::from(u16::from(field)),
                id,
            );
        }
        self.tree.columns.field = fields;
    }
}
