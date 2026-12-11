//! Fill the reusable columns, assign node positions first and resolve queued token positions on closing each segment.

use super::constants::{
    SOFT_CAP_DECODED, SOFT_CAP_ELEMENTS, SOFT_CAP_FIELD_BUCKET, SOFT_CAP_SETS, SOFT_CAP_SPARSE,
    SOFT_CAP_TEXT_BYTES, UNSPECIFIED,
};
use super::interface::TreeWrite;
use super::types::{Completion, FileTreeWriter, OpenNode, PendingToken, Segment, Structure};
use crate::numbering::{interface::Numbering as _, service::list};
use crate::tree_read::schema::{KindPostings, PostingState, SegmentRange, Spelling, TextRecord};
use crate::tree_read::service::{position, slot};
use crate::tree_read::types::{
    ChildOrdinal, DiagnosticMetadata, DiagnosticPhase, EmbeddedRoot, EmbeddedText, FieldCode,
    FileColumns, FileTree, KindBits, KindSet, MaskWord, PropertyId, PropertyKey, ReportRecord,
    SyntaxAcceptance, TreeImpact,
};
use ryo_table::{ByteSpan, Count, NO_SPAN, NameText, Offset, Position};
use std::fmt::{self, Write as _};

/// Owned buffer for one file’s decoded text.
type TextArena = String;
/// Byte offset within the arena.
type ByteIndex = usize;

/// Append the segment's column blocks, repair its child links and publish decoded text.
fn close_segment<I>(writer_state: &mut FileTreeWriter<'_, I>) {
    let first = writer_state.tree.columns.kind.len();
    if writer_state.segment == Segment::File {
        writer_state.tree.columns.topology.nodes = Count::from(first);
    }
    let mut pending = std::mem::take(&mut writer_state.pending);
    let columns = &mut writer_state.tree.columns;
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
pub(super) fn close_node<I>(writer_state: &mut FileTreeWriter<'_, I>, end: Offset) {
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

/// Build the flat per-kind CSR posting lists in two linear passes over `columns.kind`.
fn build_kind_postings(columns: &mut FileColumns) {
    let by_kind = &mut columns.topology.by_kind;
    if by_kind.state == PostingState::Ready {
        return;
    }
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

/// Recycle any populated lookup and attached-tree indexes before writing.
fn invalidate(columns: &mut FileColumns) {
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
fn resume<I>(writer: &mut FileTreeWriter<'_, I>) {
    if writer.state == Completion::Finished {
        invalidate(&mut writer.tree.columns);
        writer.state = Completion::Open;
    }
}

/// Open a node in preorder and record its parent-relative ordinal.
fn attach_node<I>(
    writer_state: &mut FileTreeWriter<'_, I>,
    kind: KindBits,
    field: FieldCode,
    start: Offset,
) {
    resume(writer_state);
    let id = position(writer_state.tree.columns.kind.len());
    if !writer_state.open.is_empty() {
        writer_state.written.push(id);
    }
    let crate::numbering::interface::ChildPlace { parent, ordinal } = writer_state.assign_child(id);
    let span = writer_state.map_span(start, start);
    {
        let columns = &mut writer_state.tree.columns;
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
    writer_state.record_element(id, parent, kind, field);
    writer_state.open.push(OpenNode {
        position: id,
        next: ChildOrdinal::from(0),
        written: writer_state.written.len(),
    });
    writer_state.cursor = writer_state.cursor.max(start);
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
fn reset_columns<I>(tree: &mut FileTree<I>) {
    let columns = &mut tree.columns;
    invalidate(columns);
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

/// Clear all per-file columns and lazy indexes, shrinking only buffers that grew past soft caps.
pub fn clear<I>(tree: &mut FileTree<I>) {
    let elem_cap = Count::from(SOFT_CAP_ELEMENTS);
    let field_cap = Count::from(SOFT_CAP_FIELD_BUCKET);
    let decoded_cap = Count::from(SOFT_CAP_DECODED);
    let sparse_cap = Count::from(SOFT_CAP_SPARSE);
    let sets_cap = Count::from(SOFT_CAP_SETS);
    let oversized_tree = tree.columns.kind.capacity() > SOFT_CAP_ELEMENTS;
    reset_columns(tree);
    let columns = &mut tree.columns;
    if oversized_tree {
        *columns
            .topology
            .spare
            .get_mut()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = ryo_table::IndexSpare::default();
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

/// Begin a parser pass, preserving the previous file's column capacity.
///
/// ```
/// use ryo_tree::{FileTree, TreeRead as _, TreeWrite as _, tree_write::service::{finished,writer}};
/// let mut tree=FileTree::<instrumentation::Off>::default(); let mut sink=writer(&mut tree, 8.into());
/// sink.enter_node(7.into(),0.into(),0.into()); sink.leave_node(1.into());
/// assert_eq!(finished(&mut sink).kind_of(0.into()), 7.into());
/// ```
pub fn writer<I>(tree: &mut FileTree<I>, kinds: Count) -> FileTreeWriter<'_, I> {
    reset_columns(tree);
    let decoded = &mut tree.columns.decoded;
    // Reuse last file's actual text record storage during this parse.
    if decoded.ready.capacity() > decoded.pending.capacity() {
        std::mem::swap(&mut decoded.ready, &mut decoded.pending);
    }
    FileTreeWriter {
        tree,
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

/// Build additional structural summaries and nearest enclosing kinds in the same pass.
///
/// ```
/// use ryo_tree::{FileTree, KindSet, TreeRead as _, TreeWrite as _, tree_write::service::{finished,structured_writer}};
/// let mut tree=FileTree::<instrumentation::Off>::default(); let mut sink=structured_writer(&mut tree, 4.into(), &[KindSet::default()]);
/// sink.enter_node(1.into(),0.into(),0.into()); sink.leave_node(1.into());
/// assert_eq!(finished(&mut sink).kind_of(0.into()),1.into());
/// ```
pub fn structured_writer<'t, I>(
    tree: &'t mut FileTree<I>,
    kinds: Count,
    sets: &[KindSet],
) -> FileTreeWriter<'t, I> {
    let mut writer_state = writer(tree, kinds);
    writer_state.mode = Structure::Structured;
    let columns = &mut writer_state.tree.columns;
    columns.enclosing_sets.extend_from_slice(sets);
    if columns.topology.enclosing.len() < sets.len() {
        columns.topology.enclosing.resize_with(sets.len(), Vec::new);
    }
    writer_state
}

/// Stage a token until the node prefix of the current segment is complete.
fn pend<I>(
    writer_state: &mut FileTreeWriter<'_, I>,
    kind: KindBits,
    field: FieldCode,
    start: Offset,
    end: Offset,
) -> Option<Position> {
    let (parent, ordinal, key) = {
        let node = writer_state.open.last_mut()?;
        let ordinal = node.next;
        node.next = u32::from(ordinal).saturating_add(1).into();
        (node.position, ordinal, position(writer_state.pending.len()))
    };
    let span = writer_state.map_span(start, end);
    writer_state.pending.push(PendingToken {
        kind,
        field,
        parent,
        ordinal,
        span,
    });
    writer_state.cursor = writer_state.cursor.max(end);
    Some(key)
}

/// Close any remaining nodes and lend the tree without copying columns.
///
/// ```
/// use ryo_tree::{FileTree, TreeRead as _, TreeWrite as _, tree_write::service::{finished,writer}};
/// let mut tree=FileTree::<instrumentation::Off>::default(); let mut sink=writer(&mut tree,2.into());
/// sink.enter_node(1.into(),0.into(),0.into()); sink.token(0.into(),0.into(),0.into(),1.into());
/// assert_eq!(finished(&mut sink).children_of(0.into()), &[1.into()]);
/// ```
pub fn finished<'w, I>(writer_state: &'w mut FileTreeWriter<'_, I>) -> &'w FileTree<I> {
    if writer_state.state == Completion::Open {
        while !writer_state.open.is_empty() {
            let cursor = writer_state.cursor;
            close_node(writer_state, cursor);
        }
        if !writer_state.pending.is_empty() {
            close_segment(writer_state);
        }
        let columns = &mut writer_state.tree.columns;
        build_kind_postings(columns);
        let width = usize::from(writer_state.kinds).max(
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
                *mask = MaskWord::from(u64::from(*mask) | (1_u64 << (kind_code % 64_usize)));
            }
        }
        writer_state.state = Completion::Finished;
    }
    writer_state.tree
}

/// Classify the completed structure, publishing field postings in traversal order.
///
/// ```
/// use ryo_tree::{FileTree, TreeRead as _, TreeWrite as _, tree_write::service::{classify_written_fields,finished,writer}};
/// let mut tree=FileTree::<instrumentation::Off>::default(); let mut sink=writer(&mut tree,4.into());
/// sink.enter_node(1.into(),0.into(),0.into()); sink.token(3.into(),0.into(),0.into(),1.into()); sink.leave_node(1.into());
/// classify_written_fields(&mut sink, |read,id| if read.kind_of(id)==3.into() {2.into()} else {0.into()});
/// assert_eq!(finished(&mut sink).ids_of_field(2.into()), &[1.into()]);
/// ```
pub fn classify_written_fields<I>(
    writer_state: &mut FileTreeWriter<'_, I>,
    classify: impl Fn(&FileTree<I>, Position) -> FieldCode,
) {
    if writer_state.state == Completion::Finished {
        return;
    }
    while !writer_state.open.is_empty() {
        let cursor = writer_state.cursor;
        close_node(writer_state, cursor);
    }
    if !writer_state.pending.is_empty() {
        close_segment(writer_state);
    }
    build_kind_postings(&mut writer_state.tree.columns);
    let mut fields = std::mem::take(&mut writer_state.tree.columns.field);
    writer_state
        .tree
        .columns
        .topology
        .by_field
        .iter_mut()
        .for_each(Vec::clear);
    for (index, role) in fields.iter_mut().enumerate() {
        let id = position(index);
        let field = classify(writer_state.tree, id);
        let columns = &mut writer_state.tree.columns;
        invalidate(columns);
        *role = field;
        list(
            &mut columns.topology.by_field,
            usize::from(u16::from(field)),
            id,
        );
    }
    writer_state.tree.columns.field = fields;
}

impl<I: instrumentation::Instruments> TreeWrite for FileTreeWriter<'_, I> {
    fn enter_node(&mut self, kind: KindBits, field: FieldCode, start: Offset) {
        attach_node(self, kind, field, start);
    }
    fn enter_implied_node(&mut self, kind: KindBits, field: FieldCode) {
        let id = position(self.tree.columns.kind.len());
        let cursor = self.cursor;
        attach_node(self, kind, field, cursor);
        let implied = &mut self.tree.columns.topology.implied;
        if let Some(previous) = implied.latest.replace(id) {
            implied.previous.push(previous);
        }
    }
    fn enter_unlocated_node(&mut self, kind: KindBits, field: FieldCode) {
        self.enter_implied_node(kind, field);
        if let Some(span) = self.tree.columns.topology.span.last_mut() {
            *span = NO_SPAN;
        }
    }
    fn leave_node(&mut self, end: Offset) {
        resume(self);
        close_node(self, end);
    }
    fn token(&mut self, kind: KindBits, field: FieldCode, start: Offset, end: Offset) {
        let pending = pend(self, kind, field, start, end);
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
        if let Some(key) = pend(self, kind, field, start, end) {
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

impl<I> fmt::Debug for FileTreeWriter<'_, I> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple(std::any::type_name::<Self>())
            .field(&self.tree)
            .field(&self.open.len())
            .field(&self.pending.len())
            .finish()
    }
}
