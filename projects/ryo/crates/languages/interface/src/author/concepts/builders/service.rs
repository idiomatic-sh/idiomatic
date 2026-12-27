//! Stateless service implementing `Builders` over a `TableBuilder`.
#[cfg(test)]
use super::constants::EMPTY_TOKEN;
use super::interface::BuildersServicePort;
use super::types::{DecodedBuffer, ElementPlacement, Parent};
use crate::author::concepts::diagnostics::constants::UNSPECIFIED_CODE;
use crate::author::concepts::diagnostics::types::Diagnostics;
use crate::author::concepts::element_reads::interface::ElementReadsServicePort;
use crate::author::concepts::element_reads::types::ExpansionBoundary;
#[cfg(test)]
use crate::author::concepts::element_reads::types::KindSum;
use crate::author::concepts::element_reads::types::Numbers;
#[cfg(test)]
use crate::author::concepts::element_reads::types::RegionSource;
use crate::author::concepts::element_reads::types::{
    BuilderEngine, DecodedProperty, DecodedRetention, ElementPropertyKey, Elements, OpenElement,
    SourceOrder, TableBuilder, TableStorage, TableWriting,
};
use crate::author::concepts::flow::types::FlowGraph;
use crate::author::concepts::symbol_table::interface::SymbolTableServicePort;
use crate::author::types::ByteSlice;
use instrumentation::{Instruments, PointName};
use ryo_relations::row_writer::types::ReportText;
use ryo_relations::terms::types::Symbol;
#[cfg(test)]
use ryo_table::table::types::ByteSpan;
use ryo_table::table::types::{Count, NameText, Offset, Position};
use ryo_tree::tree_read::types::SyntaxAcceptance;
use ryo_tree::tree_read::types::{
    ChildOrdinal, DiagnosticMetadata, DiagnosticPhase, Extent, Flags, KindBits, PropertyId,
    TreeImpact,
};
use std::fmt::{Arguments, Result as FmtResult, Write};

impl Write for DecodedBuffer<'_> {
    fn write_str(&mut self, s: &str) -> FmtResult {
        self.0.extend_from_slice(s.as_bytes());
        Ok(())
    }
}

/// Worker-bound builders operations.
pub(super) struct BuildersService<I, R, S> {
    /// Caller-selected worker instruments.
    instruments: I,
    /// Selected element reader.
    reads: R,
    /// Selected symbol table.
    table: S,
}
impl<I, R, S> BuildersService<I, R, S>
where
    I: Instruments,
    R: ElementReadsServicePort,
    S: SymbolTableServicePort,
{
    /// Bind the worker’s element reader, symbol table and recorder.
    pub(super) const fn new(instruments: I, reads: R, table: S) -> Self {
        Self {
            instruments,
            reads,
            table,
        }
    }
}
impl<I, R, S> BuildersServicePort for BuildersService<I, R, S>
where
    I: Instruments,
    R: ElementReadsServicePort,
    S: SymbolTableServicePort,
{
    fn decoded_token(
        &self,
        builder: &mut TableBuilder<'_>,
        kind: KindBits,
        start: Offset,
        end: Offset,
        decoded: NameText<'_>,
    ) {
        let engine = &mut builder.0;
        if engine.writing != TableWriting::Writes {
            return;
        }
        let text = self.token_name(engine, start, end);
        let element =
            ElementsMut(engine.elements).push_element(kind, Flags::TOKEN, start, end, text);
        if engine.keep_decoded != DecodedRetention::Keep {
            return;
        }
        let table = &mut engine.elements.0.engine;
        let bytes = table.decoded_text.as_mut();
        let from = Offset::from(u32::try_from(bytes.len()).unwrap_or(u32::MAX));
        bytes.extend_from_slice(<&str>::from(decoded).as_bytes());
        let to = Offset::from(u32::try_from(bytes.len()).unwrap_or(u32::MAX));
        table.decoded.push(DecodedProperty {
            element,
            property: PropertyId::from(0_u16),
            from,
            to,
        });
    }

    fn diagnose(
        &self,
        builder: &mut TableBuilder<'_>,
        message: ReportText<'_>,
        start: Offset,
        end: Offset,
    ) {
        builder.append_diagnostic(
            DiagnosticMetadata {
                phase: DiagnosticPhase::Parse,
                impact: TreeImpact::Incomplete,
                code: UNSPECIFIED_CODE,
            },
            message,
            start,
            end,
        );
    }

    fn enter_node(&self, builder: &mut TableBuilder<'_>, kind: KindBits, start: Offset) {
        let engine = &mut builder.0;
        if engine.writing != TableWriting::Writes {
            return;
        }
        let position = ElementsMut(engine.elements).push_element(
            kind,
            Flags::from(0_u16),
            start,
            start,
            Symbol::NO_SYMBOL,
        );
        engine.elements.0.engine.open.push(OpenElement {
            position,
            next: ChildOrdinal::from(0_u32),
        });
    }

    fn leave_node(&self, builder: &mut TableBuilder<'_>, end: Offset) {
        let engine = &mut builder.0;
        if engine.writing != TableWriting::Writes {
            return;
        }
        let elements = &mut *engine.elements;
        if let Some(open) = elements.0.engine.open.pop() {
            let current_end = u32::from(ElementsMut(elements).next_position());
            let open_pos = u32::from(open.position);
            let below = Extent::from(current_end.saturating_sub(open_pos).saturating_sub(1_u32));
            ColumnMut(&mut elements.0.size).set_at(open.position, below);
            let flags = u16::from(self.reads.flags_at(elements, open.position));
            if flags & u16::from(Flags::IMPLIED) == 0_u16 {
                ColumnMut(&mut elements.0.end).set_at(open.position, end);
            }
        }
    }

    fn node_property(
        &self,
        builder: &mut TableBuilder<'_>,
        property: PropertyId,
        value: NameText<'_>,
    ) {
        let text = <&str>::from(value);
        let written = self.node_property_fmt(builder, property, format_args!("{text}"));
        debug_assert!(
            written.is_ok(),
            "formatting a borrowed string into retained storage cannot fail"
        );
    }

    fn node_property_fmt(
        &self,
        builder: &mut TableBuilder<'_>,
        property: PropertyId,
        value: Arguments<'_>,
    ) -> FmtResult {
        let engine = &mut builder.0;
        if engine.writing != TableWriting::Writes {
            return Ok(());
        }
        let table = &mut engine.elements.0.engine;
        let Some(open) = table.open.last() else {
            return Ok(());
        };
        let element = open.position;
        let texts = table.decoded_text.as_mut();
        let checkpoint = texts.len();
        if let Err(error) = DecodedBuffer(texts).write_fmt(value) {
            texts.truncate(checkpoint);
            return Err(error);
        }
        let record_entry = DecodedProperty {
            element,
            property,
            from: Offset::from(u32::try_from(checkpoint).unwrap_or(u32::MAX)),
            to: Offset::from(u32::try_from(texts.len()).unwrap_or(u32::MAX)),
        };
        let target = ElementPropertyKey { element, property };
        let records = &mut table.decoded;
        match records.binary_search_by_key(&target, |each| ElementPropertyKey {
            element: each.element,
            property: each.property,
        }) {
            Ok(at) => {
                if let Some(slot) = records.get_mut(at) {
                    *slot = record_entry;
                }
            }
            Err(at) => records.insert(at, record_entry),
        }
        Ok(())
    }

    fn clear_elements(&self, elements: &mut Elements) {
        ElementsMut(elements).clear_and_shrink();
    }

    fn table_builder<'a>(
        &self,
        storage: TableStorage<'a>,
        source: ByteSlice<'a>,
    ) -> TableBuilder<'a> {
        self.instruments.measure_leaf(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(BuildersService.table_builder)
            )),
            || {
                let TableStorage { elements, symbols } = storage;
                ElementsMut(elements).clear_and_shrink();
                self.table.clear_symbols(symbols);
                let expected = <&[u8]>::from(source).len() / 2_usize;
                let inner = &mut elements.0;
                inner.start.values.reserve(expected);
                inner.end.values.reserve(expected);
                inner.size.values.reserve(expected);
                inner.parent.values.reserve(expected);
                inner.ordinal.values.reserve(expected);
                inner.kind.values.reserve(expected);
                inner.flags.values.reserve(expected);
                inner.text.values.reserve(expected);
                TableBuilder(BuilderEngine {
                    keep_decoded: DecodedRetention::Keep,
                    elements,
                    symbols,
                    source,
                    #[cfg(test)]
                    logical_source: RegionSource::File,
                    writing: TableWriting::Writes,
                })
            },
        )
    }

    fn token(&self, builder: &mut TableBuilder<'_>, kind: KindBits, start: Offset, end: Offset) {
        let engine = &mut builder.0;
        if engine.writing != TableWriting::Writes {
            return;
        }
        let text = self.token_name(engine, start, end);
        let position =
            ElementsMut(engine.elements).push_element(kind, Flags::TOKEN, start, end, text);
        debug_assert!(
            usize::try_from(u32::from(position)).is_ok(),
            "token position must fit usize"
        );
    }
}

/// Scoped mutable view over `Elements` avoiding multiple inherent impls across modules.
struct ElementsMut<'a>(&'a mut Elements);

impl ElementsMut<'_> {
    /// Computes parent and sibling ordinal for the next element to be appended.
    fn place(&mut self) -> ElementPlacement {
        match self.0.0.engine.open.last_mut() {
            Some(top) => {
                let ordinal = top.next;
                top.next = ChildOrdinal::from(u32::from(ordinal).saturating_add(1_u32));
                ElementPlacement {
                    parent: Parent::Of(top.position),
                    ordinal,
                }
            }
            None => ElementPlacement {
                parent: Parent::Root,
                ordinal: ChildOrdinal::from(0_u32),
            },
        }
    }

    /// Storage assigns row positions. Opening and closing a subtree use the same physical extent.
    fn next_position(&self) -> Position {
        Position::from(u32::try_from(self.0.0.kind.values.len()).unwrap_or(u32::MAX))
    }

    /// Append all columns together and return the actual row index.
    fn push_element(
        &mut self,
        kind: KindBits,
        flags: Flags,
        start: Offset,
        end: Offset,
        text: Symbol,
    ) -> Position {
        let position = self.next_position();
        let placement = self.place();
        let inner = &mut self.0.0;
        inner.kind.values.push(kind);
        inner.flags.values.push(flags);
        if inner.engine.expanded_from == ExpansionBoundary::Native
            && inner
                .start
                .values
                .last()
                .is_some_and(|previous| *previous > start)
        {
            inner.engine.source_order = SourceOrder::Reordered;
        }
        inner.start.values.push(start);
        inner.end.values.push(end);
        inner.size.values.push(Extent::from(0_u32));
        let parent = match placement.parent {
            Parent::Of(parent_pos) => parent_pos,
            Parent::Root => position,
        };
        inner.parent.values.push(parent);
        inner.ordinal.values.push(placement.ordinal);
        inner.text.values.push(text);
        position
    }

    /// Resets `self` for the next file, shrinking buffers that grew past their hysteresis trigger.
    fn clear_and_shrink(&mut self) {
        let inner = &mut self.0.0;
        #[cfg(test)]
        {
            inner.engine.names.clear();
            if inner.engine.names.capacity() > TRIGGER_SPARSE {
                inner.engine.names.shrink_to(RETAIN_SPARSE);
            }
            inner.engine.vocabulary = KindSum(0_u64);
            inner.engine.kind_start.clear();
            if inner.engine.kind_start.capacity() > TRIGGER_SPARSE {
                inner.engine.kind_start.shrink_to(RETAIN_SPARSE);
            }
            inner.engine.kind_order.clear();
            if inner.engine.kind_order.capacity() > TRIGGER_SPARSE {
                inner.engine.kind_order.shrink_to(RETAIN_SPARSE);
            }
            inner.engine.field_names.clear();
            if inner.engine.field_names.capacity() > TRIGGER_SPARSE {
                inner.engine.field_names.shrink_to(RETAIN_SPARSE);
            }
        }
        FlowMut(&mut inner.engine.flow).clear_and_shrink();
        ColumnMut(&mut inner.kind).clear_and_shrink();
        ColumnMut(&mut inner.flags).clear_and_shrink();
        ColumnMut(&mut inner.start).clear_and_shrink();
        ColumnMut(&mut inner.end).clear_and_shrink();
        ColumnMut(&mut inner.size).clear_and_shrink();
        ColumnMut(&mut inner.parent).clear_and_shrink();
        ColumnMut(&mut inner.ordinal).clear_and_shrink();
        ColumnMut(&mut inner.field).clear_and_shrink();
        ColumnMut(&mut inner.text).clear_and_shrink();
        inner.engine.source_order = SourceOrder::Forward;
        inner.engine.expanded.clear();
        if inner.engine.expanded.capacity() > TRIGGER_SPARSE {
            inner.engine.expanded.shrink_to(RETAIN_SPARSE);
        }
        inner.engine.embedded.clear();
        if inner.engine.embedded.capacity() > TRIGGER_SPARSE {
            inner.engine.embedded.shrink_to(RETAIN_SPARSE);
        }
        inner.engine.decoded.clear();
        if inner.engine.decoded.capacity() > TRIGGER_SPARSE {
            inner.engine.decoded.shrink_to(RETAIN_SPARSE);
        }
        inner.engine.decoded_text.0.clear();
        if inner.engine.decoded_text.0.capacity() > TRIGGER_BYTES {
            inner.engine.decoded_text.0.shrink_to(RETAIN_BYTES);
        }
        inner.engine.open.clear();
        if inner.engine.open.capacity() > TRIGGER_SPARSE {
            inner.engine.open.shrink_to(RETAIN_SPARSE);
        }
        inner.engine.notes.0.clear();
        if inner.engine.notes.0.capacity() > TRIGGER_BYTES {
            inner.engine.notes.0.shrink_to(RETAIN_BYTES);
        }
        DiagnosticsMut(&mut inner.engine.diagnostics).clear_and_shrink();
        inner.engine.expanded_from = ExpansionBoundary::Native;
        inner.engine.syntax_acceptance = SyntaxAcceptance::Undetermined;
    }
}

impl<I, R, S: SymbolTableServicePort> BuildersService<I, R, S> {
    /// Interns token text from either logical embedded bytes or the physical file source.
    fn token_name(&self, engine: &mut BuilderEngine<'_>, start: Offset, end: Offset) -> Symbol {
        #[cfg(test)]
        if let RegionSource::Logical(logical) = engine.logical_source {
            let start_index = usize::try_from(u32::from(start)).unwrap_or(usize::MAX);
            let end_index = usize::try_from(u32::from(end)).unwrap_or(usize::MAX);
            let bytes = <&[u8]>::from(logical)
                .get(start_index..end_index)
                .unwrap_or(&[]);
            let text = std::str::from_utf8(bytes).unwrap_or(EMPTY_TOKEN);
            return self
                .table
                .intern_derived(engine.symbols, engine.source, NameText::from(text));
        }
        self.table
            .intern_source(engine.symbols, engine.source, start, end)
    }
}

impl TableBuilder<'_> {
    /// Records a diagnostic with explicit phase, impact, and code metadata.
    fn append_diagnostic(
        &mut self,
        metadata: DiagnosticMetadata,
        message: ReportText<'_>,
        start: Offset,
        end: Offset,
    ) {
        let engine = &mut self.0;
        if engine.writing != TableWriting::Writes {
            return;
        }
        DiagnosticsMut(&mut engine.elements.0.engine.diagnostics)
            .record(metadata, message, start, end);
    }
}

/// Opens a grammar-implied node without claiming source bytes (`ryo_table::table::types::ByteSpan::NO_SPAN`).
#[cfg(test)]
pub(crate) fn enter_implied_node(builder: &mut TableBuilder<'_>, kind: KindBits) {
    let engine = &mut builder.0;
    if engine.writing != TableWriting::Writes {
        return;
    }
    let position = ElementsMut(engine.elements).push_element(
        kind,
        Flags::IMPLIED,
        ByteSpan::NO_SPAN.start,
        ByteSpan::NO_SPAN.end,
        Symbol::NO_SYMBOL,
    );
    engine.elements.0.engine.open.push(OpenElement {
        position,
        next: ChildOrdinal::from(0_u32),
    });
}

/// Scoped mutable view over one `Numbers<T>` column.
struct ColumnMut<'a, T>(&'a mut Numbers<T>);

impl<T> ColumnMut<'_, T> {
    /// Writes `value` into this column at `at`, doing nothing when `at` is out of bounds.
    #[inline]
    fn set_at(&mut self, at: Position, value: T) {
        let Ok(index) = usize::try_from(u32::from(at)) else {
            return;
        };
        if let Some(slot) = self.0.values.get_mut(index) {
            *slot = value;
        }
    }

    /// Clears column storage, shrinks oversized capacities, and resets adopted count.
    #[inline]
    fn clear_and_shrink(&mut self) {
        self.0.values.clear();
        if self.0.values.capacity() > TRIGGER_ELEMENTS {
            self.0.values.shrink_to(RETAIN_ELEMENTS);
        }
        self.0.added = Count::from(0_usize);
    }
}

/// Element capacity above which `Elements` columns shrink back to `RETAIN_ELEMENTS` (hysteresis).
const TRIGGER_ELEMENTS: usize = 131_072;

/// Retained element capacity after shrinking an oversized `Elements` table.
const RETAIN_ELEMENTS: usize = 4_096;

/// Sparse auxiliary capacity above which vectors shrink back to `RETAIN_SPARSE`.
const TRIGGER_SPARSE: usize = 4_096;

/// Retained sparse auxiliary capacity after shrinking.
const RETAIN_SPARSE: usize = 512;

/// Arena byte capacity above which text/notes buffers shrink back to `RETAIN_BYTES` (`128 KiB`).
const TRIGGER_BYTES: usize = 128 * 1024;

/// Retained arena byte capacity after shrinking (`16 KiB`).
const RETAIN_BYTES: usize = 16 * 1024;

/// Control-flow vector capacity above which buffers shrink back to `RETAIN_FLOW` (hysteresis).
const TRIGGER_FLOW: usize = 8_192;

/// Retained control-flow vector capacity after shrinking an oversized graph.
const RETAIN_FLOW: usize = 512;

/// Scoped mutable view over `FlowGraph`.
struct FlowMut<'a>(&'a mut FlowGraph);

impl FlowMut<'_> {
    /// Empties all vectors in `self` and shrinks oversized allocations back to soft caps.
    fn clear_and_shrink(&mut self) {
        let graph = &mut *self.0;
        graph.blocks.clear();
        if graph.blocks.capacity() > TRIGGER_FLOW {
            graph.blocks.shrink_to(RETAIN_FLOW);
        }
        graph.edges.clear();
        if graph.edges.capacity() > TRIGGER_FLOW {
            graph.edges.shrink_to(RETAIN_FLOW);
        }
        graph.steps.clear();
        if graph.steps.capacity() > TRIGGER_FLOW {
            graph.steps.shrink_to(RETAIN_FLOW);
        }
        graph.members.clear();
        if graph.members.capacity() > TRIGGER_FLOW {
            graph.members.shrink_to(RETAIN_FLOW);
        }
    }
}

/// Maximum diagnostic entry capacity retained between files.
const SOFT_CAP_DIAGNOSTICS: usize = 256;

/// Maximum diagnostic message text byte capacity retained between files (`4 KiB`).
const SOFT_CAP_DIAGNOSTIC_TEXT_BYTES: usize = 4 * 1024;

/// Scoped mutable view over `Diagnostics`.
struct DiagnosticsMut<'a>(&'a mut Diagnostics);

impl DiagnosticsMut<'_> {
    /// Empties recorded diagnostics and shrinks oversized buffers back to soft caps.
    fn clear_and_shrink(&mut self) {
        let found = &mut *self.0;
        found.text.0.clear();
        if found.text.0.capacity() > SOFT_CAP_DIAGNOSTIC_TEXT_BYTES {
            found.text.0.shrink_to(SOFT_CAP_DIAGNOSTIC_TEXT_BYTES);
        }
        found.from.clear();
        if found.from.capacity() > SOFT_CAP_DIAGNOSTICS {
            found.from.shrink_to(SOFT_CAP_DIAGNOSTICS);
        }
        found.to.clear();
        if found.to.capacity() > SOFT_CAP_DIAGNOSTICS {
            found.to.shrink_to(SOFT_CAP_DIAGNOSTICS);
        }
        found.start.clear();
        if found.start.capacity() > SOFT_CAP_DIAGNOSTICS {
            found.start.shrink_to(SOFT_CAP_DIAGNOSTICS);
        }
        found.end.clear();
        if found.end.capacity() > SOFT_CAP_DIAGNOSTICS {
            found.end.shrink_to(SOFT_CAP_DIAGNOSTICS);
        }
        found.code.clear();
        if found.code.capacity() > SOFT_CAP_DIAGNOSTICS {
            found.code.shrink_to(SOFT_CAP_DIAGNOSTICS);
        }
        found.phase.clear();
        if found.phase.capacity() > SOFT_CAP_DIAGNOSTICS {
            found.phase.shrink_to(SOFT_CAP_DIAGNOSTICS);
        }
        found.impact.clear();
        if found.impact.capacity() > SOFT_CAP_DIAGNOSTICS {
            found.impact.shrink_to(SOFT_CAP_DIAGNOSTICS);
        }
    }

    /// Records one diagnostic with its producer stage, stable code, and tree impact.
    fn record(
        &mut self,
        metadata: DiagnosticMetadata,
        message: ReportText<'_>,
        start: Offset,
        end: Offset,
    ) {
        let found = &mut *self.0;
        let from = Offset::from(u32::try_from(found.text.0.len()).unwrap_or(u32::MAX));
        found.from.push(from);
        found.text.0.push_str(<&str>::from(message));
        let to = Offset::from(u32::try_from(found.text.0.len()).unwrap_or(u32::MAX));
        found.to.push(to);
        found.start.push(start);
        found.end.push(end);
        found.code.push(metadata.code);
        found.phase.push(metadata.phase);
        found.impact.push(metadata.impact);
    }
}

#[cfg(test)]
pub(super) fn write_fixture<T>(column: &mut Numbers<T>, at: Position, value: T) {
    ColumnMut(column).set_at(at, value);
}
#[cfg(test)]
pub(super) fn diagnose_with_metadata(
    builder: &mut TableBuilder<'_>,
    metadata: DiagnosticMetadata,
    message: ReportText<'_>,
    start: Offset,
    end: Offset,
) {
    builder.append_diagnostic(metadata, message, start, end);
}
#[cfg(test)]
pub(super) fn clear_reports(found: &mut Diagnostics) {
    DiagnosticsMut(found).clear_and_shrink();
}
#[cfg(test)]
pub(super) fn record_report(
    found: &mut Diagnostics,
    metadata: DiagnosticMetadata,
    message: ReportText<'_>,
    start: Offset,
    end: Offset,
) {
    DiagnosticsMut(found).record(metadata, message, start, end);
}
