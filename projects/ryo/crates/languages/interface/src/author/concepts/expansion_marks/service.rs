//! Services implementing `ExpansionMarks` and test-only embedded traversal helpers.

use super::interface::ExpansionMarks;
use crate::author::concepts::element_reads::interface::ElementReads as _;
use crate::author::concepts::element_reads::service::ElementReadsService;
use crate::author::concepts::element_reads::types::{OpenElement, TableBuilder, TableWriting};
use ryo_table::table::types::{Count, Position};
use ryo_tree::tree_read::types::{ChildOrdinal, Expanded, ExpansionId};

/// Stateless unit service for `ExpansionMarks` operations.
#[derive(Clone, Copy, Debug, Default)]
pub struct ExpansionMarksService;

impl ExpansionMarks for ExpansionMarksService {
    fn adopt(&self, builder: &mut TableBuilder<'_>, host: Position) {
        let engine = builder.engine_mut();
        if engine.writing != TableWriting::Writes {
            return;
        }
        let elements = &mut *engine.elements;
        let at = ElementReadsService.end_of(elements);
        let _first: &mut Position = elements.inner_mut().engine.expanded_from.get_or_insert(at);
        let next = ElementReadsService.children(elements, host).count();
        elements.inner_mut().engine.open.push(OpenElement {
            position: host,
            next: ChildOrdinal::from(u32::try_from(next).unwrap_or(u32::MAX)),
        });
    }

    fn mark_expansion(
        &self,
        builder: &mut TableBuilder<'_>,
        element: Position,
        call_site: Position,
        expansion: ExpansionId,
    ) {
        let engine = builder.engine_mut();
        if engine.writing != TableWriting::Writes {
            return;
        }
        engine.elements.inner_mut().engine.expanded.push(Expanded {
            element,
            call_site,
            expansion,
        });
    }

    fn release(&self, builder: &mut TableBuilder<'_>) {
        let engine = builder.engine_mut();
        if engine.writing != TableWriting::Writes {
            return;
        }
        let elements = &mut *engine.elements;
        let _popped: Option<OpenElement> = elements.inner_mut().engine.open.pop();
        let end = u32::from(ElementReadsService.end_of(elements));
        let added_u32 = elements
            .inner()
            .engine
            .expanded_from
            .map_or(0_u32, |from| end.saturating_sub(u32::from(from)));
        let added = Count::from(usize::try_from(added_u32).unwrap_or(usize::MAX));
        let inner = elements.inner_mut();
        inner.kind.added = added;
        inner.flags.added = added;
        inner.start.added = added;
        inner.end.added = added;
        inner.size.added = added;
        inner.parent.added = added;
        inner.ordinal.added = added;
        inner.field.added = added;
        inner.text.added = added;
    }
}

/// Adopt a closed node for an expansion on the current walk.
#[derive(Debug)]
pub struct ExpansionAdoptionService<'i, I: instrumentation::Instruments> {
    /// The worker kit used to observe adoption independently of hydration.
    instruments: &'i I,
}

impl<'i, I: instrumentation::Instruments> ExpansionAdoptionService<'i, I> {
    /// Borrow the current walk's kit for this expansion.
    #[must_use = "use the bound service to adopt an expansion host"]
    pub const fn new(instruments: &'i I) -> Self {
        Self { instruments }
    }
}

impl<I: instrumentation::Instruments> ExpansionMarks for ExpansionAdoptionService<'_, I> {
    fn adopt(&self, builder: &mut TableBuilder<'_>, host: Position) {
        let mark = self
            .instruments
            .enter(instrumentation::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ExpansionAdoptionService.adopt)
            )));
        ExpansionMarksService.adopt(builder, host);
        self.instruments.leave(mark, &[]);
    }

    fn mark_expansion(
        &self,
        builder: &mut TableBuilder<'_>,
        element: Position,
        call_site: Position,
        expansion: ExpansionId,
    ) {
        ExpansionMarksService.mark_expansion(builder, element, call_site, expansion);
    }

    fn release(&self, builder: &mut TableBuilder<'_>) {
        ExpansionMarksService.release(builder);
    }
}

/// Parses logical embedded bytes under `host`, mapping spans without modifying native elements.
#[cfg(test)]
pub(crate) fn write_embedded(
    builder: &mut TableBuilder<'_>,
    host: Position,
    source: crate::author::types::ByteSlice<'_>,
    mapping: ryo_tree::tree_read::types::EmbeddedMapping,
    write: impl FnOnce(&mut TableBuilder<'_>),
) {
    use crate::author::concepts::element_reads::types::{BuilderEngine, DecodedRetention};
    use ryo_table::table::types::Offset;
    use ryo_tree::tree_read::types::{EmbeddedMapping, EmbeddedSource};

    if builder.engine_mut().writing != TableWriting::Writes {
        let engine = builder.engine_mut();
        let mut logical = TableBuilder::from_engine(BuilderEngine {
            keep_decoded: DecodedRetention::Keep,
            elements: engine.elements,
            symbols: engine.symbols,
            source: engine.source,
            logical_source: Some(source),
            writing: TableWriting::Discards,
        });
        write(&mut logical);
        return;
    }
    ExpansionMarksService.adopt(builder, host);
    let engine = builder.engine_mut();
    let root = ElementReadsService.end_of(engine.elements);
    let host_start = ElementReadsService.start_at(engine.elements, host);
    let host_end = ElementReadsService.end_at(engine.elements, host);
    {
        let mut logical = TableBuilder::from_engine(BuilderEngine {
            keep_decoded: DecodedRetention::Keep,
            elements: engine.elements,
            symbols: engine.symbols,
            source: engine.source,
            logical_source: Some(source),
            writing: engine.writing,
        });
        write(&mut logical);
    }
    let end = ElementReadsService.end_of(engine.elements);
    for raw_pos in u32::from(root)..u32::from(end) {
        let index = usize::try_from(raw_pos).unwrap_or(usize::MAX);
        let inner = engine.elements.inner_mut();
        if let (Some(start_slot), Some(end_slot)) = (
            inner.start.values.get_mut(index),
            inner.end.values.get_mut(index),
        ) {
            match mapping {
                EmbeddedMapping::Exact(base) => {
                    *start_slot =
                        Offset::from(u32::from(*start_slot).saturating_add(u32::from(base)));
                    *end_slot = Offset::from(u32::from(*end_slot).saturating_add(u32::from(base)));
                }
                EmbeddedMapping::WholeHost => {
                    *start_slot = host_start;
                    *end_slot = host_end;
                }
            }
        }
    }
    if root != end {
        engine
            .elements
            .inner_mut()
            .engine
            .embedded
            .push(EmbeddedSource {
                host,
                root,
                end,
                mapping,
            });
    }
    ExpansionMarksService.release(builder);
}

/// Iterates embedded source regions recorded on `elements` in append order.
#[cfg(test)]
pub(crate) fn embedded_expressions(
    elements: &crate::author::concepts::element_reads::types::Elements,
) -> impl Iterator<Item = ryo_tree::tree_read::types::EmbeddedSource> + '_ {
    elements.inner().engine.embedded.iter().copied()
}
