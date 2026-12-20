//! The types of the `spec_lookup` concept: plain data, public fields and derives, with no constructor and no inherent impl.

use ryo_language::Position;

/// What a `GenDecl` declares, by the keyword it starts with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Declares {
    /// `const`.
    Constants,
    /// `var`.
    Variables,
    /// `type`.
    Types,
    /// `import`.
    Imports,
}

/// Result of classifying what an enclosing `GenDecl` declares.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SpecDeclaration {
    /// The enclosing `GenDecl` declares this kind of item.
    Present(Declares),
    /// The enclosing parent does not carry a recognized declaration keyword.
    Absent,
}

impl From<Option<Declares>> for SpecDeclaration {
    fn from(value: Option<Declares>) -> Self {
        match value {
            Some(declares) => Self::Present(declares),
            None => Self::Absent,
        }
    }
}

impl From<SpecDeclaration> for Option<Declares> {
    fn from(value: SpecDeclaration) -> Self {
        match value {
            SpecDeclaration::Present(declares) => Some(declares),
            SpecDeclaration::Absent => None,
        }
    }
}

/// Syntactic node located within a Go specification, or absent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SpecNode {
    /// Located specification node position.
    Present(Position),
    /// No matching node is present in the specification.
    Absent,
}

impl From<Option<Position>> for SpecNode {
    fn from(value: Option<Position>) -> Self {
        match value {
            Some(position) => Self::Present(position),
            None => Self::Absent,
        }
    }
}

impl From<SpecNode> for Option<Position> {
    fn from(value: SpecNode) -> Self {
        match value {
            SpecNode::Present(position) => Some(position),
            SpecNode::Absent => None,
        }
    }
}

/// What a type declaration declares, by the type it gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Underlying {
    /// A struct type.
    Structure,
    /// An interface type.
    Interface,
    /// Another name for a type: `type A = B`.
    Alias,
    /// Any other type.
    Other,
}
