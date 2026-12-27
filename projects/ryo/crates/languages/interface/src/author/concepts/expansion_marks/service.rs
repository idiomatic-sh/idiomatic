//! Services implementing `ExpansionMarks` and test-only embedded traversal helpers.
use super::interface::ExpansionMarksServicePort;
use crate::author::concepts::element_reads::interface::ElementReadsServicePort;
use crate::author::concepts::element_reads::types::ExpansionBoundary;

use crate::author::concepts::element_reads::types::{OpenElement, TableBuilder, TableWriting};
use instrumentation::{Instruments, PointName};
use ryo_table::table::types::{Count, Position};
use ryo_tree::tree_read::types::{ChildOrdinal, Expanded, ExpansionId};

/// Resolve expansion origins with the selected reader.
pub(super) struct ExpansionMarksService<I, R> {
    /// Caller-selected worker instruments.
    instruments: I,
    /// Selected element reader.
    reads: R,
}
impl<I, R> ExpansionMarksService<I, R>
where
    I: Instruments,
    R: ElementReadsServicePort,
{
    /// Use the selected reader to project expansion origins.
    pub(super) const fn new(instruments: I, reads: R) -> Self {
        Self { instruments, reads }
    }
}
impl<I, R> ExpansionMarksServicePort for ExpansionMarksService<I, R>
where
    I: Instruments,
    R: ElementReadsServicePort,
{
    fn adopt(&self, builder: &mut TableBuilder<'_>, host: Position) {
        let engine = &mut builder.0;
        if engine.writing != TableWriting::Writes {
            return;
        }
        let elements = &mut *engine.elements;
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(ExpansionMarksService.adopt)
        )));
        let at = self.reads.end_of(elements);
        if elements.0.engine.expanded_from == ExpansionBoundary::Native {
            elements.0.engine.expanded_from = ExpansionBoundary::Adopted(at);
        }
        let next = self.reads.children(elements, host).count();
        elements.0.engine.open.push(OpenElement {
            position: host,
            next: ChildOrdinal::from(u32::try_from(next).unwrap_or(u32::MAX)),
        });
        self.instruments.leave(mark, &[]);
    }

    fn mark_expansion(
        &self,
        builder: &mut TableBuilder<'_>,
        element: Position,
        call_site: Position,
        expansion: ExpansionId,
    ) {
        let engine = &mut builder.0;
        if engine.writing != TableWriting::Writes {
            return;
        }
        engine.elements.0.engine.expanded.push(Expanded {
            element,
            call_site,
            expansion,
        });
    }

    fn release(&self, builder: &mut TableBuilder<'_>) {
        let engine = &mut builder.0;
        if engine.writing != TableWriting::Writes {
            return;
        }
        let elements = &mut *engine.elements;
        elements
            .0
            .engine
            .open
            .truncate(elements.0.engine.open.len().saturating_sub(1_usize));
        let end = u32::from(self.reads.end_of(elements));
        let added_u32 = match elements.0.engine.expanded_from {
            ExpansionBoundary::Native => 0_u32,
            ExpansionBoundary::Adopted(from) => end.saturating_sub(u32::from(from)),
        };
        let added = Count::from(usize::try_from(added_u32).unwrap_or(usize::MAX));
        let inner = &mut elements.0;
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
