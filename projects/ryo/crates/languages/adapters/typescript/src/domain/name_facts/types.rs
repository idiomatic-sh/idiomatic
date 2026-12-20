//! Names and bindings read from TypeScript syntax.

use ryo_language::Position;
use ryo_language::Symbol;

/// The exact spelling of one syntax element.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TokenSpelling<'a>(pub &'a str);

/// Whether an occurrence is a reference use or a binding/key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NameReference {
    /// The name is read where it occurs: a reference.
    Use,
    /// The name is declared or used as a key where it occurs.
    Binding,
}

/// A binding and the string literal assigned to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Assignment {
    /// The name being bound.
    pub binding: Position,
    /// The string literal it is bound to.
    pub value: Position,
}

/// Decoded string or static template literal symbol, or absent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FoundString {
    /// Interned string value symbol.
    Present(Symbol),
    /// Node does not yield a static string value.
    Absent,
}

impl From<Option<Symbol>> for FoundString {
    fn from(value: Option<Symbol>) -> Self {
        match value {
            Some(symbol) => Self::Present(symbol),
            None => Self::Absent,
        }
    }
}

impl From<FoundString> for Option<Symbol> {
    fn from(value: FoundString) -> Self {
        match value {
            FoundString::Present(symbol) => Some(symbol),
            FoundString::Absent => None,
        }
    }
}

/// Direct child token position matching a requested spelling, or absent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FoundToken {
    /// Position of the matched token child.
    Present(Position),
    /// No child token matched the spelling.
    Absent,
}

impl From<Option<Position>> for FoundToken {
    fn from(value: Option<Position>) -> Self {
        match value {
            Some(position) => Self::Present(position),
            None => Self::Absent,
        }
    }
}

impl From<FoundToken> for Option<Position> {
    fn from(value: FoundToken) -> Self {
        match value {
            FoundToken::Present(position) => Some(position),
            FoundToken::Absent => None,
        }
    }
}

/// Identifier child located before an optional token boundary, or absent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FoundIdentifier {
    /// Position of the matched identifier node.
    Present(Position),
    /// No identifier preceded the boundary.
    Absent,
}

impl From<Option<Position>> for FoundIdentifier {
    fn from(value: Option<Position>) -> Self {
        match value {
            Some(position) => Self::Present(position),
            None => Self::Absent,
        }
    }
}

impl From<FoundIdentifier> for Option<Position> {
    fn from(value: FoundIdentifier) -> Self {
        match value {
            FoundIdentifier::Present(position) => Some(position),
            FoundIdentifier::Absent => None,
        }
    }
}

/// Direct string literal assignment pair extracted from a node, or absent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FoundAssignment {
    /// Direct string literal assignment pair.
    Present(Assignment),
    /// Node does not represent a direct string literal assignment.
    Absent,
}

impl From<Option<Assignment>> for FoundAssignment {
    fn from(value: Option<Assignment>) -> Self {
        match value {
            Some(assignment) => Self::Present(assignment),
            None => Self::Absent,
        }
    }
}

impl From<FoundAssignment> for Option<Assignment> {
    fn from(value: FoundAssignment) -> Self {
        match value {
            FoundAssignment::Present(assignment) => Some(assignment),
            FoundAssignment::Absent => None,
        }
    }
}
