//! Nominal lookup outcomes for unqualified type name resolution.

use ryo_language::Position;
use ryo_language::Symbol;

/// Result of reading a single unqualified type name from a path type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PlainTypeName {
    /// The path type writes this single unqualified name.
    Plain(Symbol),
    /// The path type is qualified or writes no name.
    Absent,
}

impl From<Option<Symbol>> for PlainTypeName {
    fn from(value: Option<Symbol>) -> Self {
        match value {
            Some(symbol) => Self::Plain(symbol),
            None => Self::Absent,
        }
    }
}

impl From<PlainTypeName> for Option<Symbol> {
    fn from(value: PlainTypeName) -> Self {
        match value {
            PlainTypeName::Plain(symbol) => Some(symbol),
            PlainTypeName::Absent => None,
        }
    }
}

/// Result of resolving a plain type name to its innermost lexical declaration, import, or type parameter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LexicalBinding {
    /// Bound by the declaration, import, or type parameter at this position.
    Bound(Position),
    /// No enclosing scope binds this name.
    Unresolved,
}

impl From<Option<Position>> for LexicalBinding {
    fn from(value: Option<Position>) -> Self {
        match value {
            Some(position) => Self::Bound(position),
            None => Self::Unresolved,
        }
    }
}

impl From<LexicalBinding> for Option<Position> {
    fn from(value: LexicalBinding) -> Self {
        match value {
            LexicalBinding::Bound(position) => Some(position),
            LexicalBinding::Unresolved => None,
        }
    }
}
