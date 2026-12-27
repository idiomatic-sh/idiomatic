//! Traverse finished columns and lazily build offset indexes.

mod columns;

use super::constants::{SOFT_CAP_ELEMENTS, SOFT_CAP_TEXT_BYTES, UNSPECIFIED};
use super::interface::TreeReadServicePort;
use super::schema::{ImpliedPositions, LatestImplied, Spelling, TextRecord};
use super::types::{
    AttachedRoot, ChildOrdinal, Completion, Diagnostic, DiagnosticMetadata, DiagnosticPhase,
    DiagnosticRows, Element, ElementForm, EmbeddedRoot, EmbeddedSpan, EmbeddedSpans, EmbeddedText,
    FieldCode, FieldColumn, FileColumns, FileSummary, FileTreePoint, Implied, KindBits, KindSet,
    KindsPresent, Presence, PropertyId, PropertyKey, PropertyText, ReportRecord, SyntaxAcceptance,
    TokenDemand, TokenProjection, TokenState, TokenText, TreeImpact,
};
use crate::numbering::interface::NumberingServicePort;
use crate::numbering::types::{ActiveNode, StagedToken};
use crate::tree_events::interface::TreeEventsServicePort;
use crate::tree_lookup::interface::TreeLookupServicePort;
use crate::tree_reports::interface::TreeReportsServicePort;
use crate::tree_write::interface::TreeWriteServicePort;
use fmt::{Arguments, Debug, Formatter, Result as FmtResult};
use instrumentation::{Instruments, PointName};
use ryo_table::row_lookup::types::ColumnIndex;
use ryo_table::table::types::{ByteSpan, Count, NameText, Offset, Position};
use std::fmt::{self, Write as _};
use std::ops::Range;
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
    match columns.topology.span.get(slot(at)) {
        Some(&span) => span,
        None => ByteSpan {
            start: Offset::from(0),
            end: Offset::from(0),
        },
    }
}

/// Whether token spellings come from the outer file or an embedded logical buffer.
#[derive(Clone, Copy)]
enum SpellingOrigin {
    /// Outer file segment; as-written tokens read directly from the file source.
    OuterFile,
    /// Embedded segment backed by `self.logical`.
    Embedded,
}

impl<I, N, T, P> TreeReadService<I, N, T, P> {
    /// A live parser must supply each requested suffix before leaving its segment.
    fn require_tokens(&self) {
        assert!(
            self.columns.demand == TokenDemand::NodesOnly
                || self.columns.tokens == TokenState::Materialized,
            "materialize requested tokens before finishing or embedding"
        );
    }

    /// Share decoded and embedded spelling storage between event and live tokens.
    fn store_spelling(
        &mut self,
        origin: SpellingOrigin,
        key: Position,
        token: TokenText<'_>,
        span: ByteSpan,
    ) {
        let range = match (token, origin) {
            (TokenText::Decoded(text), _) => Some(self.append_text(<&str>::from(text))),
            (TokenText::AsWritten, SpellingOrigin::Embedded) => {
                let from = usize::try_from(u32::from(span.start)).unwrap_or(usize::MAX);
                let to = usize::try_from(u32::from(span.end)).unwrap_or(usize::MAX);
                // A split character gives an empty spelling. An absent range has no record.
                (from <= to && to <= self.logical.len()).then(|| {
                    let start = self.columns.texts.len();
                    if let Some(slice) = self.logical.get(from..to) {
                        self.columns.texts.push_str(slice);
                    }
                    start..self.columns.texts.len()
                })
            }
            (TokenText::AsWritten, SpellingOrigin::OuterFile) => None,
        };
        if let Some(text) = range {
            self.columns.decoded.pending.push(TextRecord { key, text });
        }
    }

    /// Append one spelling to the file text arena and return its byte range.
    fn append_text(&mut self, text: Spelling<'_>) -> Range<ByteIndex> {
        let start = self.columns.texts.len();
        self.columns.texts.push_str(text);
        start..self.columns.texts.len()
    }

    /// Detach every derived result before lending the reusable postings to a worker.
    fn retire_columns(&mut self) -> impl Iterator<Item = ColumnIndex> + use<I, N, T, P> {
        drop(self.columns.topology.attached.take());
        drop(self.columns.roots.take());
        [
            self.columns.topology.by_start.take(),
            self.columns.topology.by_end.take(),
        ]
        .into_iter()
        .flatten()
    }

    /// Bind index storage to this tree and initialize empty staging buffers.
    pub(super) fn new(instruments: I, numbering: N, lookup: T, publication: P) -> Self
    where
        I: Instruments,
    {
        Self {
            instruments,
            columns: FileColumns::empty(),

            publication,
            numbering,
            lookup,
            kinds: Count::ZERO,
            state: Completion::Open,
            logical: String::new(),
        }
    }
}

/// The parser records inferred positions in ascending order.
fn implied(positions: &ImpliedPositions, at: Position) -> Implied {
    match positions.latest {
        LatestImplied::At(latest)
            if at == latest || (at < latest && positions.previous.binary_search(&at).is_ok()) =>
        {
            Implied::Yes
        }
        LatestImplied::None | LatestImplied::At(_) => Implied::No,
    }
}

impl<I: Instruments, N: NumberingServicePort, T: TreeLookupServicePort, P: TreeWriteServicePort>
    TreeReadServicePort for TreeReadService<I, N, T, P>
{
    type Lookup = T;
    fn lookup(&self) -> &Self::Lookup {
        &self.lookup
    }
    fn clear(&mut self) {
        let oversized_tree = self.columns.kind.capacity() > SOFT_CAP_ELEMENTS;
        for index in self.retire_columns() {
            if !oversized_tree {
                self.lookup.recycle(index);
            }
        }
        if oversized_tree {
            self.lookup.release_postings();
        }
        self.kinds = Count::ZERO;
        self.state = Completion::Open;
        self.logical.clear();
        if self.logical.capacity() > SOFT_CAP_TEXT_BYTES {
            self.logical.shrink_to(SOFT_CAP_TEXT_BYTES);
        }
        self.numbering.trim(&mut self.columns);
    }
    fn writer(&mut self, kinds: Count) -> &mut Self {
        for index in self.retire_columns() {
            self.lookup.recycle(index);
        }
        self.numbering.reset(&mut self.columns);
        let decoded = &mut self.columns.decoded;
        // Reuse last file's actual text record storage during this parse.
        if decoded.ready.capacity() > decoded.pending.capacity() {
            std::mem::swap(&mut decoded.ready, &mut decoded.pending);
        }
        self.kinds = kinds;
        self.state = Completion::Open;
        self.logical.clear();
        if self.logical.capacity() > SOFT_CAP_TEXT_BYTES {
            self.logical.shrink_to(SOFT_CAP_TEXT_BYTES);
        }
        self
    }
    fn nodes_only_writer(&mut self, kinds: Count, source_length: Count) -> &mut Self {
        let writer = self.writer(kinds);
        writer
            .publication
            .begin_nodes_only(&mut writer.columns, source_length);
        writer
    }
    fn tokens_writer(&mut self, kinds: Count, source_length: Count) -> &mut Self {
        let writer = self.writer(kinds);
        writer
            .publication
            .begin_with_tokens(&mut writer.columns, source_length);
        writer
    }
    fn token_demand(&self) -> TokenDemand {
        self.columns.demand
    }
    fn token_state(&self) -> TokenState {
        self.columns.tokens
    }
    fn defer_tokens(&mut self) {
        self.columns.tokens = TokenState::Deferred;
    }
    fn materialize_tokens<'a>(
        &mut self,
        tokens: impl IntoIterator<Item = TokenProjection<'a>>,
    ) -> &Self {
        if self.columns.tokens == TokenState::Deferred {
            assert!(
                self.numbering.open_node() == ActiveNode::Closed
                    && self.state != Completion::Classifying,
                "close the segment and return any borrowed fields before projecting tokens"
            );
            for index in self.retire_columns() {
                self.lookup.recycle(index);
            }
            let origin = if self.numbering.embedded() == Presence::Present {
                SpellingOrigin::Embedded
            } else {
                SpellingOrigin::OuterFile
            };
            for token in tokens {
                let key = self.numbering.project(&self.columns, token);
                self.store_spelling(origin, key, token.text, token.span);
            }
            self.numbering.fill_tokens(&mut self.columns);
            self.state = Completion::Open;
        }
        self
    }
    fn structured_writer(&mut self, kinds: Count, sets: &[KindSet]) -> &mut Self {
        let writer_state = self.writer(kinds);
        writer_state.numbering.enable_structure();
        let columns = &mut writer_state.columns;
        columns.enclosing_sets.extend_from_slice(sets);
        if columns.topology.enclosing.len() < sets.len() {
            columns.topology.enclosing.resize_with(sets.len(), Vec::new);
        }
        writer_state
    }

    fn finished(&mut self) -> &Self {
        self.require_tokens();
        assert!(
            self.state != Completion::Classifying,
            "return classified fields before finishing"
        );
        if self.state == Completion::Open {
            let published = self.numbering.publish(&mut self.columns);
            debug_assert_eq!(
                usize::from(published),
                self.columns.kind.len(),
                "published posting positions must cover every recorded element"
            );
            self.publication.present(&mut self.columns, self.kinds);
            self.state = Completion::Finished;
        }
        self
    }
    fn take_fields(&mut self) -> FieldColumn {
        assert!(
            self.state != Completion::Classifying,
            "field column already taken"
        );
        if self.state == Completion::Finished {
            return FieldColumn::empty();
        }
        let published = self.numbering.publish(&mut self.columns);
        debug_assert_eq!(
            usize::from(published),
            self.columns.kind.len(),
            "published posting positions must cover every recorded element"
        );
        self.state = Completion::Classifying;
        let fields = std::mem::take(&mut self.columns.field);
        self.columns
            .topology
            .by_field
            .iter_mut()
            .for_each(Vec::clear);
        FieldColumn(fields)
    }
    fn publish_fields(&mut self, fields: FieldColumn) {
        if self.state == Completion::Finished {
            return;
        }
        assert!(
            self.state == Completion::Classifying,
            "take fields before publishing"
        );
        assert_eq!(
            fields.0.len(),
            self.columns.kind.len(),
            "one field per element"
        );
        for index in self.retire_columns() {
            self.lookup.recycle(index);
        }
        for (index, field) in fields.0.iter().copied().enumerate() {
            let code = usize::from(u16::from(field));
            if self.columns.topology.by_field.len() <= code {
                self.columns
                    .topology
                    .by_field
                    .resize_with(code + 1, Vec::new);
            }
            if let Some(bucket) = self.columns.topology.by_field.get_mut(code) {
                bucket.push(position(index));
            }
        }
        self.columns.field = fields.0;
        self.state = Completion::Open;
    }
    fn kinds(&self) -> impl Iterator<Item = KindBits> + '_ {
        self.lookup.kinds(&self.columns)
    }
    fn presence_of(&self, kind: KindBits) -> Presence {
        self.lookup.presence_of(&self.columns, kind)
    }
    fn intersects(&self, clause: &KindsPresent) -> Presence {
        self.lookup.intersects(&self.columns, clause)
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
        self.lookup.form_of(&self.columns, at)
    }
    fn subtree_end_of(&self, at: Position) -> Position {
        Element::from((&self.columns, at)).subtree_end
    }
    fn children_of(&self, at: Position) -> &[Position] {
        Element::from((&self.columns, at)).children
    }
    fn child_rows(&self, at: Position) -> impl Iterator<Item = Position> + '_ {
        self.lookup.child_rows(&self.columns, at)
    }
    fn attached_roots(&self) -> &[AttachedRoot] {
        let columns = &self.columns;
        columns.roots.get_or_init(|| {
            self.instruments
                .measure(FileTreePoint::AttachedRoots.into(), || {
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
        })
    }
    fn ids_of_kind(&self, kind: KindBits) -> &[Position] {
        &self.columns[kind]
    }
    fn ids_of_field(&self, field: FieldCode) -> &[Position] {
        &self.columns[field]
    }
    fn starting_at(&self, at: Offset) -> impl Iterator<Item = Position> + '_ {
        self.lookup.starting_at(&self.columns, at)
    }
    fn ending_at(&self, at: Offset) -> impl Iterator<Item = Position> + '_ {
        self.lookup.ending_at(&self.columns, at)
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

impl<I, N, T, P> Debug for TreeReadService<I, N, T, P> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        let columns = &self.columns;
        f.debug_tuple(std::any::type_name::<Self>())
            .field(&columns.kind.len())
            .field(&columns.topology.nodes)
            .finish()
    }
}

impl From<FileTreePoint> for PointName {
    fn from(value: FileTreePoint) -> Self {
        match value {
            FileTreePoint::AttachedRoots => {
                const { instrumentation::point_literal(super::constants::ATTACHED_ROOTS) }
            }
            FileTreePoint::Empty => {
                const { instrumentation::point_literal(super::constants::EMPTY) }
            }
            FileTreePoint::OffsetIndex => {
                const { instrumentation::point_literal(super::constants::OFFSET_INDEX) }
            }
            FileTreePoint::Postings => {
                const { instrumentation::point_literal(super::constants::POSTINGS) }
            }
            FileTreePoint::Property => {
                const { instrumentation::point_literal(super::constants::PROPERTY) }
            }
            FileTreePoint::Present => {
                const { instrumentation::point_literal(super::constants::PRESENT) }
            }
        }
    }
}

/// Owned logical spelling of an embedded parse segment.
type LogicalSource = String;

/// A reusable, measured tree shared by its read and write projections.
pub(super) struct TreeReadService<I, N, T, P> {
    /// Recorder for the lazy root index.
    instruments: I,
    /// Reusable storage and derived indexes for one file.
    columns: FileColumns,

    /// Worker numbering and posting publication.
    numbering: N,
    /// Publish the completed grammar summary.
    publication: P,
    /// Borrowed column queries bound when the worker is created.
    lookup: T,

    /// Size of the grammar vocabulary for the active pass.
    kinds: Count,
    /// Whether the columns have been lent to a reader or classifier.
    state: Completion,
    /// Logical text of the current embedded source.
    logical: LogicalSource,
}

impl<I: Instruments, N, T: TreeLookupServicePort, P: TreeWriteServicePort> TreeReportsServicePort
    for TreeReadService<I, N, T, P>
{
    fn decoded_of(&self, at: Position) -> TokenText<'_> {
        self.lookup.decoded_of(&self.columns, at)
    }
    fn property_of(&self, at: Position, property: PropertyId) -> PropertyText<'_> {
        self.instruments
            .measure_leaf(FileTreePoint::Property.into(), || {
                self.lookup.property_of(&self.columns, at, property)
            })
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

/// Byte offset within the arena.
type ByteIndex = usize;

impl<I: Instruments, N: NumberingServicePort, T: TreeLookupServicePort, P: TreeWriteServicePort>
    TreeEventsServicePort for TreeReadService<I, N, T, P>
{
    fn enter_node(&mut self, kind: KindBits, field: FieldCode, start: Offset) {
        if self.state == Completion::Finished {
            for index in self.retire_columns() {
                self.lookup.recycle(index);
            }
            self.state = Completion::Open;
        }
        self.numbering.attach(&mut self.columns, kind, field, start);
    }
    fn enter_implied_node(&mut self, kind: KindBits, field: FieldCode) {
        let id = position(self.columns.kind.len());
        let cursor = self.numbering.cursor();
        if self.state == Completion::Finished {
            for index in self.retire_columns() {
                self.lookup.recycle(index);
            }
            self.state = Completion::Open;
        }
        self.numbering
            .attach(&mut self.columns, kind, field, cursor);
        let implied = &mut self.columns.topology.implied;
        if let LatestImplied::At(previous) =
            std::mem::replace(&mut implied.latest, LatestImplied::At(id))
        {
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
        if self.state == Completion::Finished {
            for index in self.retire_columns() {
                self.lookup.recycle(index);
            }
            self.state = Completion::Open;
        }
        self.numbering.close(&mut self.columns, end);
    }
    fn token(&mut self, kind: KindBits, field: FieldCode, start: Offset, end: Offset) {
        if let StagedToken::Pending(key) =
            self.numbering
                .stage(&mut self.columns, kind, field, start, end)
        {
            let origin = if self.numbering.embedded() == Presence::Present {
                SpellingOrigin::Embedded
            } else {
                SpellingOrigin::OuterFile
            };
            self.store_spelling(origin, key, TokenText::AsWritten, ByteSpan { start, end });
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
        if let StagedToken::Pending(key) =
            self.numbering
                .stage(&mut self.columns, kind, field, start, end)
        {
            self.store_spelling(
                SpellingOrigin::OuterFile,
                key,
                TokenText::Decoded(text),
                ByteSpan { start, end },
            );
        }
    }
    fn node_property(&mut self, property: PropertyId, text: NameText<'_>) {
        let wrote = self.node_property_fmt(property, format_args!("{}", <&str>::from(text)));
        debug_assert!(wrote.is_ok(), "appending literal parser text cannot fail");
    }
    fn node_property_fmt(&mut self, property: PropertyId, text: Arguments<'_>) -> FmtResult {
        let ActiveNode::Open(element) = self.numbering.open_node() else {
            return Ok(());
        };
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
        let text = self.append_text(<&str>::from(message));
        self.columns.diagnostics.push(TextRecord {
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
        self.require_tokens();
        for index in self.retire_columns() {
            self.lookup.recycle(index);
        }
        debug_assert!(
            self.numbering.open_node() == ActiveNode::Closed,
            "an embedded segment starts after its host closes"
        );
        self.logical.clear();
        if self.logical.capacity() > SOFT_CAP_TEXT_BYTES {
            self.logical.shrink_to(SOFT_CAP_TEXT_BYTES);
        }
        self.instruments
            .measure_leaf(FileTreePoint::Present.into(), || {
                let root = position(self.columns.kind.len());
                if self.columns.demand == TokenDemand::NodesOnly {
                    self.columns.tokens = TokenState::Deferred;
                }
                self.numbering.begin_embedded(host, text.mapping, root);
                self.logical.push_str(<&str>::from(text.text));
                EmbeddedRoot(root)
            })
    }
}

impl<I, N, T, P> AsRef<FileColumns> for TreeReadService<I, N, T, P> {
    fn as_ref(&self) -> &FileColumns {
        &self.columns
    }
}
