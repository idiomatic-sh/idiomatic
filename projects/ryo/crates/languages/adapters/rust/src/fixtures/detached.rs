//! Alternate tree topology for reader substitution tests.

/// Alternate relationships and position selections used by the walk tests.
#[derive(Clone, Copy)]
pub(crate) enum Traversal {
    /// Every element is its own parent.
    Detached,
    /// Positions one and two point to each other.
    Cyclic,
    /// Omit the requested number of positions after the root in file-local traversal.
    Sparse(u32),
}
/// Override one traversal property and preserve all other table operations.
#[derive(Clone)]
pub(crate) struct ScriptedElements(
    pub(crate) ryo_language::ElementReadsService,
    pub(crate) Traversal,
);
use ryo_language::{
    ChildOrdinal, Children, Count, Diagnostic, Elements, FirstToken, Flags, KindBits, Offset,
    Position, Symbol,
};
impl ryo_language::FirstTokens for ScriptedElements {
    fn first_token_text(&self, elements: &Elements, of: Position) -> FirstToken {
        self.0.first_token_text(elements, of)
    }
}
impl ryo_language::ElementReads for ScriptedElements {
    fn children<'e>(&self, elements: &'e Elements, parent: Position) -> Children<'e> {
        self.0.children(elements, parent)
    }
    fn diagnostic_count(&self, elements: &Elements) -> Count {
        self.0.diagnostic_count(elements)
    }
    fn diagnostics<'e>(&self, elements: &'e Elements) -> impl Iterator<Item = Diagnostic<'e>> + 'e {
        self.0.diagnostics(elements)
    }
    fn end_at(&self, elements: &Elements, position: Position) -> Offset {
        self.0.end_at(elements, position)
    }
    fn end_of(&self, elements: &Elements) -> Position {
        self.0.end_of(elements)
    }

    fn flags_at(&self, elements: &Elements, at: Position) -> Flags {
        self.0.flags_at(elements, at)
    }
    fn kind_at(&self, elements: &Elements, position: Position) -> KindBits {
        self.0.kind_at(elements, position)
    }
    fn last_at(&self, elements: &Elements, at: Position) -> Position {
        self.0.last_at(elements, at)
    }
    fn ordinal_at(&self, elements: &Elements, at: Position) -> ChildOrdinal {
        self.0.ordinal_at(elements, at)
    }
    fn parent_at(&self, elements: &Elements, at: Position) -> Position {
        match (self.1, u32::from(at)) {
            (Traversal::Detached, _) => at,
            (Traversal::Cyclic, 1) => Position::from(2),
            (Traversal::Cyclic, 2) => Position::from(1),
            _ => self.0.parent_at(elements, at),
        }
    }
    fn positions(&self, elements: &Elements) -> impl Iterator<Item = Position> {
        self.0.positions(elements).filter(move |at| match self.1 {
            Traversal::Sparse(skipped) => !(1..=skipped).contains(&u32::from(*at)),
            Traversal::Detached | Traversal::Cyclic => true,
        })
    }
    fn start_at(&self, elements: &Elements, position: Position) -> Offset {
        self.0.start_at(elements, position)
    }
    fn text_at(&self, elements: &Elements, at: Position) -> Symbol {
        self.0.text_at(elements, at)
    }
}
