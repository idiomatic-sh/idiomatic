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
    SourceOrder, TableBuilder, TableWriting,
};
use crate::author::concepts::flow::types::FlowGraph;
use crate::author::concepts::symbol_table::interface::SymbolTableServicePort;
use crate::author::concepts::symbol_table::types::Symbols;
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
        let element = push(engine.elements, kind, Flags::TOKEN, start, end, text);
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
        append_diagnostic(
            builder,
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
        let position = push(
            engine.elements,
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
            let current_end = u32::from(next_position(elements));
            let open_pos = u32::from(open.position);
            let below = Extent::from(current_end.saturating_sub(open_pos).saturating_sub(1_u32));
            set_number(&mut elements.0.size, open.position, below);
            let flags = u16::from(self.reads.flags_at(elements, open.position));
            if flags & u16::from(Flags::IMPLIED) == 0_u16 {
                set_number(&mut elements.0.end, open.position, end);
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
        clear_elements(elements);
    }

    fn table_builder<'a>(
        &self,
        elements: &'a mut Elements,
        symbols: &'a mut Symbols,
        source: ByteSlice<'a>,
    ) -> TableBuilder<'a> {
        self.instruments.measure_leaf(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(BuildersService.table_builder)
            )),
            || {
                clear_elements(elements);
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
        let position = push(engine.elements, kind, Flags::TOKEN, start, end, text);
        debug_assert!(
            usize::try_from(u32::from(position)).is_ok(),
            "token position must fit usize"
        );
    }
}

/// Computes parent and sibling ordinal for the next element to be appended.
fn place(elements: &mut Elements) -> ElementPlacement {
    match elements.0.engine.open.last_mut() {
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
fn next_position(elements: &Elements) -> Position {
    Position::from(u32::try_from(elements.0.kind.values.len()).unwrap_or(u32::MAX))
}

/// Append all columns together and return the actual row index.
fn push(
    elements: &mut Elements,
    kind: KindBits,
    flags: Flags,
    start: Offset,
    end: Offset,
    text: Symbol,
) -> Position {
    let position = next_position(elements);
    let placement = place(elements);
    let inner = &mut elements.0;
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
/// Records a diagnostic with explicit phase, impact, and code metadata.
fn append_diagnostic(
    builder: &mut TableBuilder<'_>,
    metadata: DiagnosticMetadata,
    message: ReportText<'_>,
    start: Offset,
    end: Offset,
) {
    let engine = &mut builder.0;
    if engine.writing != TableWriting::Writes {
        return;
    }
    record(
        &mut engine.elements.0.engine.diagnostics,
        metadata,
        message,
        start,
        end,
    );
}

/// Opens a grammar-implied node without claiming source bytes (`ryo_table::table::types::ByteSpan::NO_SPAN`).
#[cfg(test)]
pub(crate) fn enter_implied_node(builder: &mut TableBuilder<'_>, kind: KindBits) {
    let engine = &mut builder.0;
    if engine.writing != TableWriting::Writes {
        return;
    }
    let position = push(
        engine.elements,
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
/// Writes `value` into `column` at `at`, doing nothing when `at` is out of bounds.
#[inline]
fn set_number<T>(column: &mut Numbers<T>, at: Position, value: T) {
    let Ok(index) = usize::try_from(u32::from(at)) else {
        return;
    };
    if let Some(slot) = column.values.get_mut(index) {
        *slot = value;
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

/// Clears `vec` and shrinks it back to `retain` when its capacity exceeds `trigger`.
#[inline]
fn clear_and_shrink_vec<T>(vec: &mut Vec<T>, trigger: Count, retain: Count) {
    vec.clear();
    if vec.capacity() > usize::from(trigger) {
        vec.shrink_to(usize::from(retain));
    }
}

/// Resets `elements` for the next file, shrinking buffers that grew past their hysteresis trigger.
fn clear_elements(elements: &mut Elements) {
    let trigger_elem = Count::from(TRIGGER_ELEMENTS);
    let retain_elem = Count::from(RETAIN_ELEMENTS);
    let trigger_sparse = Count::from(TRIGGER_SPARSE);
    let retain_sparse = Count::from(RETAIN_SPARSE);
    let trigger_bytes = Count::from(TRIGGER_BYTES);
    let retain_bytes = Count::from(RETAIN_BYTES);
    let inner = &mut elements.0;
    #[cfg(test)]
    {
        clear_and_shrink_vec(&mut inner.engine.names, trigger_sparse, retain_sparse);
        inner.engine.vocabulary = KindSum(0_u64);
        clear_and_shrink_vec(&mut inner.engine.kind_start, trigger_sparse, retain_sparse);
        clear_and_shrink_vec(&mut inner.engine.kind_order, trigger_sparse, retain_sparse);
        clear_and_shrink_vec(&mut inner.engine.field_names, trigger_sparse, retain_sparse);
    }
    clear_flow(&mut inner.engine.flow);
    clear_and_shrink_vec(&mut inner.kind.values, trigger_elem, retain_elem);
    clear_and_shrink_vec(&mut inner.flags.values, trigger_elem, retain_elem);
    clear_and_shrink_vec(&mut inner.start.values, trigger_elem, retain_elem);
    clear_and_shrink_vec(&mut inner.end.values, trigger_elem, retain_elem);
    clear_and_shrink_vec(&mut inner.size.values, trigger_elem, retain_elem);
    clear_and_shrink_vec(&mut inner.parent.values, trigger_elem, retain_elem);
    clear_and_shrink_vec(&mut inner.ordinal.values, trigger_elem, retain_elem);
    clear_and_shrink_vec(&mut inner.field.values, trigger_elem, retain_elem);
    clear_and_shrink_vec(&mut inner.text.values, trigger_elem, retain_elem);
    let zero = Count::from(0_usize);
    inner.kind.added = zero;
    inner.flags.added = zero;
    inner.start.added = zero;
    inner.end.added = zero;
    inner.size.added = zero;
    inner.parent.added = zero;
    inner.ordinal.added = zero;
    inner.field.added = zero;
    inner.text.added = zero;
    inner.engine.source_order = SourceOrder::Forward;
    clear_and_shrink_vec(&mut inner.engine.expanded, trigger_sparse, retain_sparse);
    clear_and_shrink_vec(&mut inner.engine.embedded, trigger_sparse, retain_sparse);
    clear_and_shrink_vec(&mut inner.engine.decoded, trigger_sparse, retain_sparse);
    clear_and_shrink_vec(
        inner.engine.decoded_text.as_mut(),
        trigger_bytes,
        retain_bytes,
    );
    clear_and_shrink_vec(&mut inner.engine.open, trigger_sparse, retain_sparse);
    clear_and_shrink_vec(inner.engine.notes.as_mut(), trigger_bytes, retain_bytes);
    clear(&mut inner.engine.diagnostics);
    inner.engine.expanded_from = ExpansionBoundary::Native;
    inner.engine.syntax_acceptance = SyntaxAcceptance::Undetermined;
}

/// Control-flow vector capacity above which buffers shrink back to `RETAIN_FLOW` (hysteresis).
const TRIGGER_FLOW: usize = 8_192;

/// Retained control-flow vector capacity after shrinking an oversized graph.
const RETAIN_FLOW: usize = 512;

/// Clears `vec` and shrinks it back to `RETAIN_FLOW` when oversized past `TRIGGER_FLOW`.
#[inline]
fn shrink_flow_vec<T>(vec: &mut Vec<T>) {
    vec.clear();
    if vec.capacity() > TRIGGER_FLOW {
        vec.shrink_to(RETAIN_FLOW);
    }
}

/// Empties all vectors in `graph` and shrinks oversized allocations back to soft caps.
fn clear_flow(graph: &mut FlowGraph) {
    shrink_flow_vec(&mut graph.blocks);
    shrink_flow_vec(&mut graph.edges);
    shrink_flow_vec(&mut graph.steps);
    shrink_flow_vec(&mut graph.members);
}
/// Maximum diagnostic entry capacity retained between files.
const SOFT_CAP_DIAGNOSTICS: usize = 256;

/// Maximum diagnostic message text byte capacity retained between files (`4 KiB`).
const SOFT_CAP_DIAGNOSTIC_TEXT_BYTES: usize = 4 * 1024;

/// Clears `vec` and shrinks it back to `SOFT_CAP_DIAGNOSTICS` when oversized.
#[inline]
fn shrink_diag_vec<T>(vec: &mut Vec<T>) {
    vec.clear();
    if vec.capacity() > SOFT_CAP_DIAGNOSTICS {
        vec.shrink_to(SOFT_CAP_DIAGNOSTICS);
    }
}

/// Empties recorded diagnostics and shrinks oversized buffers back to soft caps.
fn clear(found: &mut Diagnostics) {
    found.text.0.clear();
    if found.text.0.capacity() > SOFT_CAP_DIAGNOSTIC_TEXT_BYTES {
        found.text.0.shrink_to(SOFT_CAP_DIAGNOSTIC_TEXT_BYTES);
    }
    shrink_diag_vec(&mut found.from);
    shrink_diag_vec(&mut found.to);
    shrink_diag_vec(&mut found.start);
    shrink_diag_vec(&mut found.end);
    shrink_diag_vec(&mut found.code);
    shrink_diag_vec(&mut found.phase);
    shrink_diag_vec(&mut found.impact);
}

/// Records one diagnostic with its producer stage, stable code, and tree impact.
fn record(
    found: &mut Diagnostics,
    metadata: DiagnosticMetadata,
    message: ReportText<'_>,
    start: Offset,
    end: Offset,
) {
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

#[cfg(test)]
pub(super) fn write_fixture<T>(column: &mut Numbers<T>, at: Position, value: T) {
    set_number(column, at, value);
}
#[cfg(test)]
pub(super) fn diagnose_with_metadata(
    builder: &mut TableBuilder<'_>,
    metadata: DiagnosticMetadata,
    message: ReportText<'_>,
    start: Offset,
    end: Offset,
) {
    append_diagnostic(builder, metadata, message, start, end);
}
#[cfg(test)]
pub(super) fn clear_reports(found: &mut Diagnostics) {
    clear(found);
}
#[cfg(test)]
pub(super) fn record_report(
    found: &mut Diagnostics,
    metadata: DiagnosticMetadata,
    message: ReportText<'_>,
    start: Offset,
    end: Offset,
) {
    record(found, metadata, message, start, end);
}
