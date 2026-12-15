//! Traverse finished columns and lazily build offset indexes.

use super::schema::AttachedChild;
/// Native address of an item within a contiguous storage column.
type StorageIndex = usize;
use instrumentation::Instruments;
use ryo_table::row_lookup::{
    interface::RowLookupServicePort,
    types::{ColumnIndex, IndexKey},
};

/// Retire the lazy indexes before editing the published tree.
fn clear_probes(columns: &mut FileColumns) -> [Option<ColumnIndex>; 2] {
    drop(columns.topology.attached.take());
    drop(columns.roots.take());
    [
        columns.topology.by_start.take(),
        columns.topology.by_end.take(),
    ]
}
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

impl<I: Instruments, L, N, T, P> TreeReadService<I, L, N, T, P> {
    /// Bind index storage to this tree and initialize empty staging buffers.
    pub(super) fn new(instruments: I, indexes: L, numbering: N, text: T, publication: P) -> Self
    where
        L: RowLookupServicePort,
    {
        Self {
            columns: FileColumns::default(),
            instruments,
            publication,
            numbering,
            text,
            builder: std::sync::Mutex::new(indexes.clone()),
            indexes,
            staging: Staging {
                kinds: Count::default(),
                open: Vec::new(),
                written: Vec::new(),
                pending: Vec::new(),
                segment: Segment::File,
                segment_start: Position::from(0),
                cursor: Offset::from(0),
                state: Completion::Open,
                logical: String::new(),
                mode: Structure::Plain,
            },
        }
    }

    /// Recycle released posting buffers without locking an ordinary warm probe.
    fn recycle(&self, stale: [Option<ColumnIndex>; 2])
    where
        L: RowLookupServicePort,
    {
        if stale.iter().all(Option::is_none) {
            return;
        }
        let mut builder = self
            .builder
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        for index in stale.into_iter().flatten() {
            let _retained = builder.give_back(index);
        }
    }
    /// Build a previously unrequested offset index, reusing this tree's spare capacity.
    fn offset_index(&self, side: Boundary) -> ColumnIndex
    where
        I: Instruments,
        L: RowLookupServicePort,
    {
        let build = || {
            let topology = &self.columns.topology;
            let mut builder = self
                .builder
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            builder.build(topology.span.iter().map(|span| {
                IndexKey::from(u64::from(u32::from(match side {
                    Boundary::Start => span.start,
                    Boundary::End => span.end,
                })))
            }))
        };
        self.instruments
            .measure(FileTreePoint::OffsetIndex.into(), build)
    }

    /// Borrow matching element positions from an initialized offset index.
    fn positions_at<'a>(
        &self,
        index: &'a ColumnIndex,
        at: Offset,
    ) -> impl Iterator<Item = Position> + 'a
    where
        L: RowLookupServicePort,
    {
        self.indexes
            .get(index, IndexKey::from(u64::from(u32::from(at))))
            .0
            .iter()
            .map(|row| Position::from(u32::from(*row)))
    }
}
/// The parser records inferred positions in ascending order.
fn implied(positions: &super::schema::ImpliedPositions, at: Position) -> Implied {
    if positions.latest.is_some_and(|latest| {
        at == latest || (at < latest && positions.previous.binary_search(&at).is_ok())
    }) {
        Implied::Yes
    } else {
        Implied::No
    }
}

impl<
    I: Instruments,
    L: RowLookupServicePort + 'static,
    N: NumberingServicePort,
    T: TreeTextServicePort,
    P: crate::tree_write::interface::TreeWriteServicePort,
> TreeReadServicePort for TreeReadService<I, L, N, T, P>
{
    fn clear(&mut self) {
        let oversized_tree = self.columns.kind.capacity() > SOFT_CAP_ELEMENTS;
        let stale = clear_probes(&mut self.columns);
        self.recycle(stale);
        self.numbering.reset(&mut self.columns);
        let columns = &mut self.columns;
        if oversized_tree {
            *self
                .builder
                .get_mut()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = self.indexes.clone();
        }
        self.numbering.trim(&mut self.staging, columns);
    }
    fn writer(&mut self, kinds: Count) -> &mut Self {
        let stale = clear_probes(&mut self.columns);
        self.recycle(stale);
        self.numbering.reset(&mut self.columns);
        let decoded = &mut self.columns.decoded;
        // Reuse last file's actual text record storage during this parse.
        if decoded.ready.capacity() > decoded.pending.capacity() {
            std::mem::swap(&mut decoded.ready, &mut decoded.pending);
        }
        self.staging.kinds = kinds;
        self.staging.open.clear();
        self.staging.written.clear();
        self.staging.pending.clear();
        self.staging.segment = Segment::File;
        self.staging.segment_start = Position::from(0);
        self.staging.cursor = Offset::from(0);
        self.staging.state = Completion::Open;
        self.staging.logical.clear();
        self.staging.mode = Structure::Plain;
        self
    }
    fn structured_writer(&mut self, kinds: Count, sets: &[KindSet]) -> &mut Self {
        let writer_state = self.writer(kinds);
        writer_state.staging.mode = Structure::Structured;
        let columns = &mut writer_state.columns;
        columns.enclosing_sets.extend_from_slice(sets);
        if columns.topology.enclosing.len() < sets.len() {
            columns.topology.enclosing.resize_with(sets.len(), Vec::new);
        }
        writer_state
    }

    fn finished(&mut self) -> &Self {
        if self.staging.state == Completion::Open {
            let _published = self.numbering.publish(&mut self.staging, &mut self.columns);
            self.publication
                .present(&mut self.columns, self.staging.kinds);
            self.staging.state = Completion::Finished;
        }
        self
    }
    fn take_fields(&mut self) -> Vec<FieldCode> {
        if self.staging.state == Completion::Finished {
            return Vec::new();
        }
        let _published = self.numbering.publish(&mut self.staging, &mut self.columns);
        let fields = std::mem::take(&mut self.columns.field);
        self.columns
            .topology
            .by_field
            .iter_mut()
            .for_each(Vec::clear);
        fields
    }
    fn publish_fields(&mut self, fields: Vec<FieldCode>) {
        if self.staging.state == Completion::Finished {
            return;
        }
        assert_eq!(
            fields.len(),
            self.columns.kind.len(),
            "one field per element"
        );
        let stale = clear_probes(&mut self.columns);
        self.recycle(stale);
        for (index, field) in fields.iter().copied().enumerate() {
            list(
                &mut self.columns.topology.by_field,
                usize::from(u16::from(field)),
                position(index),
            );
        }
        self.columns.field = fields;
    }
    fn kinds(&self) -> impl Iterator<Item = KindBits> + '_ {
        self.numbering.kinds(&self.columns.present)
    }
    fn presence_of(&self, kind: KindBits) -> Presence {
        self.numbering.presence_of(&self.columns.present, kind)
    }
    fn intersects(&self, clause: &KindsPresent) -> Presence {
        self.numbering.intersects(&self.columns.present, clause)
    }
    fn kind_codes(&self) -> &[KindBits] {
        FileSummary::from(&self.columns).kinds
    }
    fn has_embedded_segments(&self) -> Presence {
        if self.columns.segments.is_empty() {
            Presence::Absent
        } else {
            Presence::Present
        }
    }

    fn kind_of(&self, at: Position) -> KindBits {
        Element::from((&self.columns, at)).kind
    }
    fn parent_of(&self, at: Position) -> Position {
        Element::from((&self.columns, at)).parent
    }
    fn span_of(&self, at: Position) -> ByteSpan {
        Element::from((&self.columns, at)).span
    }
    fn field_of(&self, at: Position) -> FieldCode {
        Element::from((&self.columns, at)).field
    }
    fn ordinal_of(&self, at: Position) -> ChildOrdinal {
        Element::from((&self.columns, at)).ordinal
    }
    fn implied_of(&self, at: Position) -> Implied {
        implied(&self.columns.topology.implied, at)
    }
    fn form_of(&self, at: Position) -> ElementForm {
        let columns = &self.columns;
        let segment = columns.segments.partition_point(|seg| seg.end <= at);
        if let Some(seg) = columns.segments.get(segment)
            && at >= seg.root
        {
            if at >= seg.tokens {
                ElementForm::Token
            } else {
                ElementForm::Node
            }
        } else if slot(at) >= usize::from(columns.topology.nodes) && slot(at) < columns.kind.len() {
            ElementForm::Token
        } else {
            ElementForm::Node
        }
    }
    fn subtree_end_of(&self, at: Position) -> Position {
        Element::from((&self.columns, at)).subtree_end
    }
    fn children_of(&self, at: Position) -> &[Position] {
        Element::from((&self.columns, at)).children
    }
    fn child_rows(&self, at: Position) -> impl Iterator<Item = Position> + '_ {
        let columns = &self.columns;
        let attached = columns.topology.attached.get_or_init(|| {
            let mut roots: Vec<_> = columns
                .segments
                .iter()
                .map(|segment| AttachedChild {
                    host: segment.host,
                    root: segment.root,
                })
                .collect();
            roots.sort_unstable();
            roots
        });
        let first = attached.partition_point(|child| child.host < at);
        self.children_of(at)
            .iter()
            .copied()
            .chain(
                attached
                    .get(first..)
                    .unwrap_or_default()
                    .iter()
                    .take_while(move |child| child.host == at)
                    .map(|child| child.root),
            )
            .filter(move |child| *child != at && self.parent_of(*child) == at)
    }
    fn attached_roots(&self) -> &[AttachedRoot] {
        let columns = &self.columns;
        columns.roots.get_or_init(|| {
            columns
                .topology
                .parent
                .iter()
                .copied()
                .enumerate()
                .skip(1)
                .filter(|(idx, parent)| *idx == slot(*parent))
                .map(|(_, root)| AttachedRoot {
                    field: self.field_of(root),
                    root,
                })
                .collect()
        })
    }
    fn ids_of_kind(&self, kind: KindBits) -> &[Position] {
        &self.columns[kind]
    }
    fn ids_of_field(&self, field: FieldCode) -> &[Position] {
        &self.columns[field]
    }
    fn starting_at(&self, at: Offset) -> impl Iterator<Item = Position> + '_ {
        let index = self
            .columns
            .topology
            .by_start
            .get_or_init(|| self.offset_index(Boundary::Start));
        self.positions_at(index, at)
    }
    fn ending_at(&self, at: Offset) -> impl Iterator<Item = Position> + '_ {
        let index = self
            .columns
            .topology
            .by_end
            .get_or_init(|| self.offset_index(Boundary::End));
        self.positions_at(index, at)
    }
    fn kinds_present(&self) -> &KindsPresent {
        &self.columns.present
    }
    fn node_count(&self) -> Count {
        FileSummary::from(&self.columns).nodes
    }
    fn element_count(&self) -> Count {
        FileSummary::from(&self.columns).elements
    }
    fn own_end(&self) -> Position {
        FileSummary::from(&self.columns).own_end
    }
}

impl<I, L, N, T, P> fmt::Debug for TreeReadService<I, L, N, T, P> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let columns = &self.columns;
        f.debug_tuple(std::any::type_name::<Self>())
            .field(&columns.kind.len())
            .field(&columns.topology.nodes)
            .finish()
    }
}

impl From<FileTreePoint> for instrumentation::PointName {
    fn from(value: FileTreePoint) -> Self {
        use instrumentation::point_literal;
        match value {
            FileTreePoint::Empty => const { point_literal(super::constants::EMPTY) },
            FileTreePoint::OffsetIndex => const { point_literal(super::constants::OFFSET_INDEX) },
            FileTreePoint::Postings => const { point_literal(super::constants::POSTINGS) },
            FileTreePoint::Property => const { point_literal(super::constants::PROPERTY) },
            FileTreePoint::Present => const { point_literal(super::constants::PRESENT) },
        }
    }
}

use super::constants::{SOFT_CAP_ELEMENTS, UNSPECIFIED};
use super::interface::TreeReadServicePort;
use super::schema::{Spelling, TextRecord};
use super::types::{
    AttachedRoot, ChildOrdinal, Completion, Diagnostic, DiagnosticMetadata, DiagnosticPhase,
    ElementForm, EmbeddedRoot, EmbeddedSpan, EmbeddedText, FieldCode, FileColumns, FileTreePoint,
    Implied, KindBits, KindSet, KindsPresent, Presence, PropertyId, PropertyKey, PropertyText,
    ReportRecord, Segment, Staging, Structure, SyntaxAcceptance, TokenText, TreeImpact,
};
use crate::numbering::interface::NumberingServicePort;
use crate::tree_events::interface::TreeEventsServicePort;
use crate::tree_reports::interface::TreeReportsServicePort;
use crate::tree_text::interface::TreeTextServicePort;
use ryo_table::table::types::{ByteSpan, Count, NameText, Offset, Position};
use std::fmt::{self, Write as _};

/// One lazy lookup boundary.
#[derive(Clone, Copy)]
enum Boundary {
    /// First byte.
    Start,
    /// Exclusive upper bound.
    End,
}
/// A reusable, measured tree shared by its read and write projections.
pub(super) struct TreeReadService<I, L, N, T, P> {
    /// Reusable storage and derived indexes for one file.
    columns: FileColumns,
    /// Worker kit shared with the offset index builder.
    instruments: I,
    /// Worker numbering and posting publication.
    numbering: N,
    /// Publish the completed grammar summary.
    publication: P,
    /// Worker text observations.
    text: T,
    /// The index service chosen when the worker is composed.
    indexes: L,
    /// Shared posting buffers for both lazily built offset indexes.
    builder: std::sync::Mutex<L>,
    /// Parser state retained while lending the tree to a writer.
    staging: Staging,
}

impl<
    I: Instruments,
    L,
    N,
    T: TreeTextServicePort,
    P: crate::tree_write::interface::TreeWriteServicePort,
> TreeReportsServicePort for TreeReadService<I, L, N, T, P>
{
    fn decoded_of(&self, at: Position) -> TokenText<'_> {
        let columns = &self.columns;
        let records = &columns.decoded.ready;
        let Ok(index) = records.binary_search_by_key(&at, |entry| entry.key) else {
            return TokenText::AsWritten;
        };
        records
            .get(index)
            .and_then(|entry| columns.texts.get(entry.text.clone()))
            .map_or(TokenText::AsWritten, |text| {
                TokenText::Decoded(NameText::from(text))
            })
    }
    fn property_of(&self, at: Position, property: PropertyId) -> PropertyText<'_> {
        self.text.property_of(&self.columns, at, property)
    }
    fn diagnostics(&self) -> impl ExactSizeIterator<Item = Diagnostic<'_>> + '_ {
        DiagnosticRows::from(&self.columns)
    }
    fn embedded_segments(&self) -> impl Iterator<Item = EmbeddedSpan> + '_ {
        EmbeddedSpans::from(&self.columns)
    }
    fn acceptance_of(&self) -> SyntaxAcceptance {
        FileSummary::from(&self.columns).acceptance
    }
    fn syntax_error_count(&self) -> Count {
        FileSummary::from(&self.columns).errors
    }
}

/// Offset in a posting list.
type Bucket = usize;
/// Append an element to a grammar posting list, extending the vocabulary if necessary.
fn list(buckets: &mut Vec<Vec<Position>>, code: Bucket, id: Position) {
    if buckets.len() <= code {
        buckets.resize_with(code + 1, Vec::new);
    }
    if let Some(bucket) = buckets.get_mut(code) {
        bucket.push(id);
    }
}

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

impl<
    I: Instruments,
    L: RowLookupServicePort + 'static,
    N: NumberingServicePort,
    T: TreeTextServicePort,
    P: crate::tree_write::interface::TreeWriteServicePort,
> TreeEventsServicePort for TreeReadService<I, L, N, T, P>
{
    fn enter_node(&mut self, kind: KindBits, field: FieldCode, start: Offset) {
        if self.staging.state == Completion::Finished {
            let stale = clear_probes(&mut self.columns);
            self.recycle(stale);
            self.staging.state = Completion::Open;
        }
        self.numbering
            .attach(&mut self.staging, &mut self.columns, kind, field, start);
    }
    fn enter_implied_node(&mut self, kind: KindBits, field: FieldCode) {
        let id = position(self.columns.kind.len());
        let cursor = self.staging.cursor;
        if self.staging.state == Completion::Finished {
            let stale = clear_probes(&mut self.columns);
            self.recycle(stale);
            self.staging.state = Completion::Open;
        }
        self.numbering
            .attach(&mut self.staging, &mut self.columns, kind, field, cursor);
        let implied = &mut self.columns.topology.implied;
        if let Some(previous) = implied.latest.replace(id) {
            implied.previous.push(previous);
        }
    }
    fn enter_unlocated_node(&mut self, kind: KindBits, field: FieldCode) {
        self.enter_implied_node(kind, field);
        if let Some(span) = self.columns.topology.span.last_mut() {
            *span = ByteSpan::NO_SPAN;
        }
    }
    fn leave_node(&mut self, end: Offset) {
        if self.staging.state == Completion::Finished {
            let stale = clear_probes(&mut self.columns);
            self.recycle(stale);
            self.staging.state = Completion::Open;
        }
        self.numbering
            .close(&mut self.staging, &mut self.columns, end);
    }
    fn token(&mut self, kind: KindBits, field: FieldCode, start: Offset, end: Offset) {
        let pending = self.numbering.stage(
            &mut self.staging,
            &mut self.columns,
            kind,
            field,
            start,
            end,
        );
        if let Segment::Embedded(..) = self.staging.segment
            && let crate::numbering::types::StagedToken::Pending(key) = pending
        {
            let from = usize::try_from(u32::from(start)).unwrap_or(usize::MAX);
            let to = usize::try_from(u32::from(end)).unwrap_or(usize::MAX);
            if from <= to && to <= self.staging.logical.len() {
                // The historical byte reader records an empty spelling for an
                // existing range that splits a character. An absent range has no record.
                let text = self.staging.logical.get(from..to).unwrap_or_default();
                let columns = &mut self.columns;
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
        if let crate::numbering::types::StagedToken::Pending(key) = self.numbering.stage(
            &mut self.staging,
            &mut self.columns,
            kind,
            field,
            start,
            end,
        ) {
            let columns = &mut self.columns;
            let text = append_text(&mut columns.texts, <&str>::from(text));
            columns.decoded.pending.push(TextRecord { key, text });
        }
    }
    fn node_property(&mut self, property: PropertyId, text: NameText<'_>) {
        let wrote = self.node_property_fmt(property, format_args!("{}", <&str>::from(text)));
        debug_assert!(wrote.is_ok(), "appending literal parser text cannot fail");
    }
    fn node_property_fmt(&mut self, property: PropertyId, text: fmt::Arguments<'_>) -> fmt::Result {
        let Some(node) = self.staging.open.last() else {
            return Ok(());
        };
        let element = node.position;
        let columns = &mut self.columns;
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
        let columns = &mut self.columns;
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
        self.columns.acceptance = acceptance;
    }
    fn embed(&mut self, host: Position, text: EmbeddedText<'_>) -> EmbeddedRoot {
        debug_assert!(
            self.staging.open.is_empty(),
            "an embedded segment starts after its host closes"
        );
        let root = position(self.columns.kind.len());
        self.staging.segment = Segment::Embedded(host, text.mapping);
        self.staging.segment_start = root;
        self.staging.logical.clear();
        self.staging.logical.push_str(<&str>::from(text.text));
        EmbeddedRoot(root)
    }
}

impl FieldCode {
    /// A field absent from the grammar.
    pub const NO_FIELD: Self = Self(0);
}
impl super::types::Flags {
    /// A written token.
    pub const TOKEN: Self = Self(1);
    /// An implied node.
    pub const IMPLIED: Self = Self(2);
}
impl KindBits {
    /// Initial parser vocabulary budget.
    pub const KIND_LIMIT: Count = Count(1024);
}
impl fmt::Debug for FileColumns {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple(std::any::type_name::<Self>())
            .field(&self.kind.len())
            .finish()
    }
}

impl fmt::Debug for Staging {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple(std::any::type_name::<Self>())
            .field(&self.open.len())
            .field(&self.pending.len())
            .finish()
    }
}

impl<I, L, N, T, P> AsRef<FileColumns> for TreeReadService<I, L, N, T, P> {
    fn as_ref(&self) -> &FileColumns {
        &self.columns
    }
}

use super::types::{DiagnosticRows, Element, EmbeddedSpans, FileSummary};
impl<'a> From<(&'a FileColumns, Position)> for Element<'a> {
    #[inline]
    fn from((columns, at): (&'a FileColumns, Position)) -> Self {
        Self {
            kind: columns.kind.get(slot(at)).copied().unwrap_or_default(),
            parent: columns.topology.parent.get(slot(at)).copied().unwrap_or(at),
            span: span_of_columns(columns, at),
            field: columns
                .field
                .get(slot(at))
                .copied()
                .unwrap_or(FieldCode::NO_FIELD),
            ordinal: columns
                .ordinal
                .get(slot(at))
                .copied()
                .unwrap_or_else(|| ChildOrdinal::from(0)),
            subtree_end: columns
                .topology
                .subtree_end
                .get(slot(at))
                .copied()
                .unwrap_or_else(|| Position::from(u32::from(at).saturating_add(1))),
            children: children_of_columns(columns, at),
        }
    }
}

impl<'a> From<&'a FileColumns> for FileSummary<'a> {
    #[inline]
    fn from(columns: &'a FileColumns) -> Self {
        Self {
            kinds: &columns.kind,
            elements: Count::from(columns.kind.len()),
            nodes: columns.topology.nodes,
            own_end: columns
                .segments
                .first()
                .map_or_else(|| position(columns.kind.len()), |segment| segment.root),
            acceptance: columns.acceptance,
            errors: Count::from(columns.diagnostics.len()),
        }
    }
}
impl std::ops::Index<KindBits> for FileColumns {
    type Output = [Position];
    fn index(&self, index: KindBits) -> &Self::Output {
        let by_kind = &self.topology.by_kind;
        let code = usize::from(u16::from(index));
        let Some(&[start, end]) = by_kind.offsets.get(code..code + 2_usize) else {
            return &[];
        };
        let from = usize::try_from(start).unwrap_or(usize::MAX);
        let to = usize::try_from(end).unwrap_or(usize::MAX);
        by_kind.positions.get(from..to).unwrap_or_default()
    }
}
impl std::ops::Index<FieldCode> for FileColumns {
    type Output = [Position];
    fn index(&self, index: FieldCode) -> &Self::Output {
        self.topology
            .by_field
            .get(usize::from(u16::from(index)))
            .map(Vec::as_slice)
            .unwrap_or_default()
    }
}
