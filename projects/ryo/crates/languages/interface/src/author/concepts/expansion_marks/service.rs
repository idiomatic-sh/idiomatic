//! Services implementing `ExpansionMarks` and test-only embedded traversal helpers.
use super::interface::ExpansionMarksServicePort;
use crate::author::concepts::element_reads::interface::ElementReadsServicePort;

#[cfg(test)]
use crate::author::concepts::element_reads::types::Elements;
#[cfg(test)]
use crate::author::concepts::element_reads::types::{BuilderEngine, DecodedRetention};
use crate::author::concepts::element_reads::types::{OpenElement, TableBuilder, TableWriting};
#[cfg(test)]
use crate::author::types::ByteSlice;
use instrumentation::{Instruments, PointName};
#[cfg(test)]
use ryo_table::table::types::Offset;
use ryo_table::table::types::{Count, Position};
use ryo_tree::tree_read::types::{ChildOrdinal, Expanded, ExpansionId};
#[cfg(test)]
use ryo_tree::tree_read::types::{EmbeddedMapping, EmbeddedSource};

/// Worker-bound expansion_marks operations.
pub(super) struct ExpansionMarksService<I, R> {
    /// Caller-selected worker instruments.
    instruments: I,
    /// Selected ElementReads policy.
    reads: R,
}
impl<I, R> ExpansionMarksService<I, R>
where
    I: Instruments,
    R: ElementReadsServicePort,
{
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
        let engine = builder.as_mut();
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
        let _first: &mut Position = elements.as_mut().engine.expanded_from.get_or_insert(at);
        let next = self.reads.children(elements, host).count();
        elements.as_mut().engine.open.push(OpenElement {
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
        let engine = builder.as_mut();
        if engine.writing != TableWriting::Writes {
            return;
        }
        engine.elements.as_mut().engine.expanded.push(Expanded {
            element,
            call_site,
            expansion,
        });
    }

    fn release(&self, builder: &mut TableBuilder<'_>) {
        let engine = builder.as_mut();
        if engine.writing != TableWriting::Writes {
            return;
        }
        let elements = &mut *engine.elements;
        let _popped: Option<OpenElement> = elements.as_mut().engine.open.pop();
        let end = u32::from(self.reads.end_of(elements));
        let added_u32 = elements
            .as_ref()
            .engine
            .expanded_from
            .map_or(0_u32, |from| end.saturating_sub(u32::from(from)));
        let added = Count::from(usize::try_from(added_u32).unwrap_or(usize::MAX));
        let inner = elements.as_mut();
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
