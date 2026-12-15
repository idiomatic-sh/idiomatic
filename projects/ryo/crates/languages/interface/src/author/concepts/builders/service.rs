//! Stateless service implementing `Builders` over a `TableBuilder`.
use super::interface::Builders;
use super::types::{DecodedBuffer, ElementPlacement, Parent};
use crate::author::concepts::diagnostics::constants::UNSPECIFIED_CODE;
use crate::author::concepts::diagnostics::service as diagnostics;
use crate::author::concepts::element_reads::interface::ElementReads as _;
use crate::author::concepts::element_reads::service as element_reads;
use crate::author::concepts::element_reads::service::ElementReadsService;
use crate::author::concepts::element_reads::types::{
    BuilderEngine, DecodedProperty, DecodedRetention, ElementPropertyKey, Elements, OpenElement,
    SourceOrder, TableBuilder, TableWriting,
};
use crate::author::concepts::symbol_table::interface::SymbolTable as _;
use crate::author::concepts::symbol_table::service as symbol_table;
use crate::author::concepts::symbol_table::service::SymbolTableService;
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::ByteSlice;
use instrumentation::{Instruments, PointName};
use ryo_relations::row_writer::types::ReportText;
use ryo_relations::terms::types::Symbol;
#[cfg(test)]
use ryo_table::table::types::ByteSpan;
use ryo_table::table::types::{NameText, Offset, Position};
#[cfg(test)]
use ryo_tree::tree_read::types::SyntaxAcceptance;
use ryo_tree::tree_read::types::{
    ChildOrdinal, DiagnosticMetadata, DiagnosticPhase, Extent, Flags, KindBits, PropertyId,
    TreeImpact,
};
use std::fmt::{Arguments, Result as FmtResult, Write};

/// Stateless unit service for `Builders` operations.
#[derive(Clone, Copy, Debug, Default)]
pub struct BuildersService;

/// Open a file table on the worker hydrating the walk.
#[derive(Debug)]
pub struct TableBuilderService<'i, I: Instruments> {
    /// Borrowed from the current walk.
    instruments: &'i I,
}

impl<'i, I: Instruments> TableBuilderService<'i, I> {
    /// Bind table initialization to this worker.
    #[must_use = "use the bound service to open the table"]
    pub const fn new(instruments: &'i I) -> Self {
        Self { instruments }
    }

    /// Clear the previous file's table and symbols and lend a writer over the new source.
    #[must_use = "the builder writes the new file"]
    pub fn table_builder<'a>(
        &self,
        elements: &'a mut Elements,
        symbols: &'a mut Symbols,
        source: ByteSlice<'a>,
    ) -> TableBuilder<'a> {
        self.instruments.measure_leaf(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(TableBuilderService.table_builder)
            )),
            || BuildersService.table_builder(elements, symbols, source),
        )
    }
}

impl Write for DecodedBuffer<'_> {
    fn write_str(&mut self, s: &str) -> FmtResult {
        self.0.extend_from_slice(s.as_bytes());
        Ok(())
    }
}

impl Builders for BuildersService {
    fn decoded_token(
        &self,
        builder: &mut TableBuilder<'_>,
        kind: KindBits,
        start: Offset,
        end: Offset,
        decoded: NameText<'_>,
    ) {
        let engine = builder.engine_mut();
        if engine.writing != TableWriting::Writes {
            return;
        }
        let text = token_name(engine, start, end);
        let element = pushed(engine.elements, kind, Flags::TOKEN, start, end, text);
        if engine.keep_decoded != DecodedRetention::Keep {
            return;
        }
        let table = &mut engine.elements.inner_mut().engine;
        let bytes = table.decoded_text.as_mut_vec();
        let from = Offset::from(u32::try_from(bytes.len()).unwrap_or(u32::MAX));
        bytes.extend_from_slice(<&str>::from(decoded).as_bytes());
        let to = Offset::from(u32::try_from(bytes.len()).unwrap_or(u32::MAX));
        table.decoded.push(DecodedProperty {
            element,
            property: PropertyId::default(),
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
        diagnose_with_metadata(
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
        let engine = builder.engine_mut();
        if engine.writing != TableWriting::Writes {
            return;
        }
        let position = pushed(
            engine.elements,
            kind,
            Flags::from(0_u16),
            start,
            start,
            Symbol::NO_SYMBOL,
        );
        engine.elements.inner_mut().engine.open.push(OpenElement {
            position,
            next: ChildOrdinal::from(0_u32),
        });
    }

    fn leave_node(&self, builder: &mut TableBuilder<'_>, end: Offset) {
        let engine = builder.engine_mut();
        if engine.writing != TableWriting::Writes {
            return;
        }
        let elements = &mut *engine.elements;
        if let Some(open) = elements.inner_mut().engine.open.pop() {
            let current_end = u32::from(ElementReadsService.end_of(elements));
            let open_pos = u32::from(open.position);
            let below = Extent::from(current_end.saturating_sub(open_pos).saturating_sub(1_u32));
            element_reads::set_number(&mut elements.inner_mut().size, open.position, below);
            let flags = u16::from(ElementReadsService.flags_at(elements, open.position));
            if flags & u16::from(Flags::IMPLIED) == 0_u16 {
                element_reads::set_number(&mut elements.inner_mut().end, open.position, end);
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
        let engine = builder.engine_mut();
        if engine.writing != TableWriting::Writes {
            return Ok(());
        }
        let table = &mut engine.elements.inner_mut().engine;
        let Some(open) = table.open.last() else {
            return Ok(());
        };
        let element = open.position;
        let texts = table.decoded_text.as_mut_vec();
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
        element_reads::clear_elements(elements);
    }

    fn table_builder<'a>(
        &self,
        elements: &'a mut Elements,
        symbols: &'a mut Symbols,
        source: ByteSlice<'a>,
    ) -> TableBuilder<'a> {
        element_reads::clear_elements(elements);
        SymbolTableService.clear_symbols(symbols);
        let expected = <&[u8]>::from(source).len() / 2_usize;
        let inner = elements.inner_mut();
        inner.start.values.reserve(expected);
        inner.end.values.reserve(expected);
        inner.size.values.reserve(expected);
        inner.parent.values.reserve(expected);
        inner.ordinal.values.reserve(expected);
        inner.kind.values.reserve(expected);
        inner.flags.values.reserve(expected);
        inner.text.values.reserve(expected);
        TableBuilder::from_engine(BuilderEngine {
            keep_decoded: DecodedRetention::Keep,
            elements,
            symbols,
            source,
            logical_source: None,
            writing: TableWriting::Writes,
        })
    }

    fn token(&self, builder: &mut TableBuilder<'_>, kind: KindBits, start: Offset, end: Offset) {
        let engine = builder.engine_mut();
        if engine.writing != TableWriting::Writes {
            return;
        }
        let text = token_name(engine, start, end);
        push(engine.elements, kind, Flags::TOKEN, start, end, text);
    }
}

/// Computes parent and sibling ordinal for the next element to be appended.
fn place(elements: &mut Elements) -> ElementPlacement {
    match elements.inner_mut().engine.open.last_mut() {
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

/// Appends one element and returns its assigned position.
fn pushed(
    elements: &mut Elements,
    kind: KindBits,
    flags: Flags,
    start: Offset,
    end: Offset,
    text: Symbol,
) -> Position {
    let position = ElementReadsService.end_of(elements);
    push(elements, kind, flags, start, end, text);
    position
}

/// Appends one element row across all element columns.
fn push(
    elements: &mut Elements,
    kind: KindBits,
    flags: Flags,
    start: Offset,
    end: Offset,
    text: Symbol,
) {
    let position = ElementReadsService.end_of(elements);
    let placement = place(elements);
    let inner = elements.inner_mut();
    inner.kind.values.push(kind);
    inner.flags.values.push(flags);
    if inner.engine.expanded_from.is_none()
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
    inner.size.values.push(Extent::default());
    let parent = match placement.parent {
        Parent::Of(parent_pos) => parent_pos,
        Parent::Root => position,
    };
    inner.parent.values.push(parent);
    inner.ordinal.values.push(placement.ordinal);
    inner.text.values.push(text);
}

/// Interns token text from either logical embedded bytes or the physical file source.
fn token_name(engine: &mut BuilderEngine<'_>, start: Offset, end: Offset) -> Symbol {
    if let Some(logical) = engine.logical_source {
        let start_index = usize::try_from(u32::from(start)).unwrap_or(usize::MAX);
        let end_index = usize::try_from(u32::from(end)).unwrap_or(usize::MAX);
        let bytes = <&[u8]>::from(logical)
            .get(start_index..end_index)
            .unwrap_or_default();
        let text = std::str::from_utf8(bytes).unwrap_or_default();
        SymbolTableService.intern_derived(engine.symbols, engine.source, NameText::from(text))
    } else {
        symbol_table::intern(engine.symbols, engine.source, start, end)
    }
}

/// Records a diagnostic with explicit phase, impact, and code metadata.
pub(crate) fn diagnose_with_metadata(
    builder: &mut TableBuilder<'_>,
    metadata: DiagnosticMetadata,
    message: ReportText<'_>,
    start: Offset,
    end: Offset,
) {
    let engine = builder.engine_mut();
    if engine.writing != TableWriting::Writes {
        return;
    }
    diagnostics::record(
        &mut engine.elements.inner_mut().engine.diagnostics,
        metadata,
        message,
        start,
        end,
    );
}

/// Opens a discarding builder that ignores all writes for parser-cost tests.
#[cfg(test)]
pub(crate) fn discarding_builder<'a>(
    elements: &'a mut Elements,
    symbols: &'a mut Symbols,
    source: ByteSlice<'a>,
) -> TableBuilder<'a> {
    TableBuilder::from_engine(BuilderEngine {
        keep_decoded: DecodedRetention::Keep,
        elements,
        symbols,
        source,
        logical_source: None,
        writing: TableWriting::Discards,
    })
}

/// Records the parser's syntax acceptance verdict on the underlying table.
#[cfg(test)]
pub(crate) fn set_syntax_acceptance(builder: &mut TableBuilder<'_>, acceptance: SyntaxAcceptance) {
    builder
        .engine_mut()
        .elements
        .inner_mut()
        .engine
        .syntax_acceptance = acceptance;
}

/// Opens a grammar-implied node without claiming source bytes (`ryo_table::table::types::ByteSpan::NO_SPAN`).
#[cfg(test)]
pub(crate) fn enter_implied_node(builder: &mut TableBuilder<'_>, kind: KindBits) {
    let engine = builder.engine_mut();
    if engine.writing != TableWriting::Writes {
        return;
    }
    let position = pushed(
        engine.elements,
        kind,
        Flags::IMPLIED,
        ByteSpan::NO_SPAN.start,
        ByteSpan::NO_SPAN.end,
        Symbol::NO_SYMBOL,
    );
    engine.elements.inner_mut().engine.open.push(OpenElement {
        position,
        next: ChildOrdinal::from(0_u32),
    });
}
