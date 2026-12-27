//! Services implementing read-only queries over an `Elements` table.
use super::interface::ElementReadsServicePort;

use super::types::{ChildCursorState, Children, Elements, FirstToken, Numbers};
#[cfg(test)]
use super::types::{CompletionEngine, ElementCompletion};
use crate::author::concepts::diagnostics::constants::UNSPECIFIED_CODE;
use crate::author::concepts::diagnostics::types::Diagnostics;
use ryo_table::table::types::NameText;
use ryo_tree::tree_read::types::{DiagnosticMetadata, DiagnosticPhase, TreeImpact};

use instrumentation::{Instruments, PointName};
use ryo_relations::terms::types::Symbol;
use ryo_table::table::types::{Count, Offset, Position};
use ryo_tree::tree_read::types::{ChildOrdinal, Diagnostic, Extent, Flags, KindBits};

impl<'a> Children<'a> {
    /// Constructs a direct-child iterator over `[next, last]` in `elements`.
    #[inline]
    const fn range(
        elements: &'a Elements,
        next: Position,
        last: Position,
        state: ChildCursorState,
    ) -> Self {
        Self {
            elements,
            next,
            last,
            state,
        }
    }
}

#[cfg(test)]
impl<'a> ElementCompletion<'a> {
    /// Wraps a `CompletionEngine` inside an `ElementCompletion`.
    #[inline]
    pub(crate) const fn from_engine(engine: CompletionEngine<'a>) -> Self {
        Self(engine)
    }

    /// Borrows the underlying `CompletionEngine` mutably.
    #[inline]
    pub(crate) const fn engine_mut(&mut self) -> &mut CompletionEngine<'a> {
        &mut self.0
    }
}

/// Read positions and properties from a worker’s elements.
#[derive(Clone)]
pub(super) struct ElementReadsService<I> {
    /// Caller-selected worker instruments.
    instruments: I,
}
impl<I> ElementReadsService<I>
where
    I: Instruments,
{
    /// Observe element reads with the supplied worker instruments.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I> ElementReadsServicePort for ElementReadsService<I>
where
    I: Instruments,
{
    fn children<'e>(&self, elements: &'e Elements, parent: Position) -> Children<'e> {
        let last = self.last_at(elements, parent);
        match u32::from(parent).checked_add(1_u32) {
            Some(next) => Children::range(
                elements,
                Position::from(next),
                last,
                ChildCursorState::Active,
            ),
            None => Children::range(elements, parent, last, ChildCursorState::Exhausted),
        }
    }

    fn diagnostic_count(&self, elements: &Elements) -> Count {
        Count::from(elements.0.engine.diagnostics.from.len())
    }

    fn diagnostics<'e>(&self, elements: &'e Elements) -> impl Iterator<Item = Diagnostic<'e>> + 'e {
        listed(&elements.0.engine.diagnostics)
    }

    fn end_at(&self, elements: &Elements, position: Position) -> Offset {
        number_or(&elements.0.end, position, Offset::from(0_u32))
    }

    fn end_of(&self, elements: &Elements) -> Position {
        Position::from(u32::try_from(elements.0.kind.values.len()).unwrap_or(u32::MAX))
    }

    fn first_token_text(&self, elements: &Elements, of: Position) -> FirstToken {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(ElementReadsService.first_token_text)
        )));
        let token_bit = u16::from(Flags::TOKEN);
        let answer = self
            .children(elements, of)
            .find(|each| u16::from(self.flags_at(elements, *each)) & token_bit != 0_u16)
            .map_or(FirstToken::NoToken, |each| {
                FirstToken::Text(self.text_at(elements, each))
            });
        self.instruments.leave(mark, &[]);
        answer
    }

    fn flags_at(&self, elements: &Elements, at: Position) -> Flags {
        number_or(&elements.0.flags, at, Flags::from(0_u16))
    }

    fn kind_at(&self, elements: &Elements, position: Position) -> KindBits {
        number_or(&elements.0.kind, position, KindBits::ZERO)
    }

    fn last_at(&self, elements: &Elements, at: Position) -> Position {
        let below = size_at(elements, at);
        Position::from(u32::from(at).saturating_add(u32::from(below)))
    }

    fn ordinal_at(&self, elements: &Elements, at: Position) -> ChildOrdinal {
        number_or(&elements.0.ordinal, at, ChildOrdinal::from(0_u32))
    }

    fn parent_at(&self, elements: &Elements, at: Position) -> Position {
        number_or(&elements.0.parent, at, Position::from(0_u32))
    }

    fn positions(&self, elements: &Elements) -> impl Iterator<Item = Position> {
        let limit = u32::try_from(usize::from(real_count(elements))).unwrap_or(u32::MAX);
        (0_u32..limit).map(Position::from)
    }

    fn start_at(&self, elements: &Elements, position: Position) -> Offset {
        number_or(&elements.0.start, position, Offset::from(0_u32))
    }

    fn text_at(&self, elements: &Elements, at: Position) -> Symbol {
        number_or(&elements.0.text, at, Symbol::NO_SYMBOL)
    }
}

/// Reads the column cell at `at`, returning `fallback` when `at` is out of bounds.
#[inline]
fn number_or<T>(column: &Numbers<T>, at: Position, fallback: T) -> T
where
    T: Copy,
{
    let Ok(slot) = usize::try_from(u32::from(at)) else {
        return fallback;
    };
    match column.values.get(slot) {
        Some(&value) => value,
        None => fallback,
    }
}

/// Number of descendants below `at`, or zero when `at` is out of bounds.
#[inline]
#[must_use = "discarding the subtree size drops the descendant count"]
fn size_at(elements: &Elements, at: Position) -> Extent {
    number_or(&elements.0.size, at, Extent::from(0_u32))
}

/// Number of elements belonging to the file's own tree (excluding adopted rows).
#[inline]
#[must_use = "discarding the count drops the native element count"]
fn real_count(elements: &Elements) -> Count {
    let kind = &elements.0.kind;
    Count::from(kind.values.len().saturating_sub(usize::from(kind.added)))
}

/// Iterates over every recorded diagnostic in insertion order.
fn listed(found: &Diagnostics) -> impl Iterator<Item = Diagnostic<'_>> {
    found
        .from
        .iter()
        .zip(&found.to)
        .enumerate()
        .map(|(number, (from, to))| {
            let from_index = usize::try_from(u32::from(*from)).unwrap_or(usize::MAX);
            let to_index = usize::try_from(u32::from(*to)).unwrap_or(usize::MAX);
            let message = match found.text.0.get(from_index..to_index) {
                Some(text) => NameText::from(text),
                None => NameText::from(""),
            };
            Diagnostic {
                start: match found.start.get(number) {
                    Some(&start) => start,
                    None => Offset::from(0_u32),
                },
                end: match found.end.get(number) {
                    Some(&end) => end,
                    None => Offset::from(0_u32),
                },
                message,
                metadata: DiagnosticMetadata {
                    phase: match found.phase.get(number) {
                        Some(&phase) => phase,
                        None => DiagnosticPhase::Parse,
                    },
                    impact: match found.impact.get(number) {
                        Some(&impact) => impact,
                        None => TreeImpact::Incomplete,
                    },
                    code: match found.code.get(number) {
                        Some(&code) => code,
                        None => UNSPECIFIED_CODE,
                    },
                },
            }
        })
}
#[cfg(test)]
pub(super) fn listed_reports(found: &Diagnostics) -> impl Iterator<Item = Diagnostic<'_>> {
    listed(found)
}

impl Iterator for Children<'_> {
    type Item = Position;

    fn next(&mut self) -> Option<Position> {
        if self.state == ChildCursorState::Exhausted || self.next > self.last {
            self.state = ChildCursorState::Exhausted;
            return None;
        }
        let child = self.next;
        let Ok(slot) = usize::try_from(u32::from(child)) else {
            return None;
        };
        let size = *self.elements.0.size.values.get(slot)?;
        let step = u32::from(size).checked_add(1_u32);
        match step.and_then(|delta| u32::from(child).checked_add(delta)) {
            Some(following) => self.next = Position::from(following),
            None => self.state = ChildCursorState::Exhausted,
        }
        Some(child)
    }
}
