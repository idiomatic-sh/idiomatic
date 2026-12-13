//! Alternate tree topology for reader substitution tests.

/// Treat all elements as their own parents so identifiers cannot have a token-tree parent.
#[derive(Clone)]
pub(crate) struct Detached(pub(crate) ryo_language::ElementReadsService);
use ryo_language::{
    ChildOrdinal, Children, Count, Diagnostic, Elements, FirstToken, Flags, KindBits, Offset,
    Position, Symbol,
};
impl ryo_language::FirstTokens for Detached {
    fn first_token_text(&self, elements: &Elements, of: Position) -> FirstToken {
        self.0.first_token_text(elements, of)
    }
}
impl ryo_language::ElementReads for Detached {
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
    fn parent_at(&self, _: &Elements, at: Position) -> Position {
        at
    }
    fn positions(&self, elements: &Elements) -> impl Iterator<Item = Position> {
        self.0.positions(elements)
    }
    fn start_at(&self, elements: &Elements, position: Position) -> Offset {
        self.0.start_at(elements, position)
    }
    fn text_at(&self, elements: &Elements, at: Position) -> Symbol {
        self.0.text_at(elements, at)
    }
}
