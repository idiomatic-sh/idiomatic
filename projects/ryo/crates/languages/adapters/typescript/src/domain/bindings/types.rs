//! The types of the `bindings` concept: plain data, public fields and derives, with no constructor and no inherent impl.

use ryo_language::DeclarationKind;
use ryo_language::Position;
use ryo_language::Symbol;

/// Primary declaration position resolved for a reference, or absent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ResolvedDeclaration {
    /// Primary declaration position.
    Present(Position),
    /// Reference does not resolve to an in-file declaration.
    Absent,
}

impl From<Option<Position>> for ResolvedDeclaration {
    fn from(value: Option<Position>) -> Self {
        match value {
            Some(position) => Self::Present(position),
            None => Self::Absent,
        }
    }
}

impl From<ResolvedDeclaration> for Option<Position> {
    fn from(value: ResolvedDeclaration) -> Self {
        match value {
            ResolvedDeclaration::Present(position) => Some(position),
            ResolvedDeclaration::Absent => None,
        }
    }
}

/// Usage context word symbol (`value`, `type`, `write`, `read-write`) for a reference, or absent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReferenceContext {
    /// Interned reference context word symbol.
    Present(Symbol),
    /// Position carries no recorded semantic reference fact.
    Absent,
}

impl From<Option<Symbol>> for ReferenceContext {
    fn from(value: Option<Symbol>) -> Self {
        match value {
            Some(symbol) => Self::Present(symbol),
            None => Self::Absent,
        }
    }
}

impl From<ReferenceContext> for Option<Symbol> {
    fn from(value: ReferenceContext) -> Self {
        match value {
            ReferenceContext::Present(symbol) => Some(symbol),
            ReferenceContext::Absent => None,
        }
    }
}

/// One name a declaration binds: the `defines` row it gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Definition {
    /// The declaration: a parameter, or the node that declares the name.
    pub id: Position,
    /// The binding identifier that names it.
    pub binding: Position,
    /// The scope the name binds in.
    pub owner: Position,
    /// What kind of declaration it is.
    pub kind: DeclarationKind,
}
