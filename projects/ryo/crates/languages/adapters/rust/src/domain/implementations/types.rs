//! The types of the `implementations` concept: plain data, public fields and derives, with no constructor and no inherent impl.
use crate::domain::spelling::types::RustSpelling;
use ryo_language::Offset;
use ryo_language::Position;

/// The header of an `impl`: its name, and where it is written, from its `impl` keyword to its body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Header {
    /// The header without its generics and where clause, single-spaced.
    pub name: RustSpelling,
    /// Where it starts.
    pub from: Offset,
    /// Where it ends.
    pub to: Offset,
}

/// Result of reading an `impl` header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ImplHeader {
    /// Found a complete `impl` header.
    Found(Header),
    /// The node carries no `impl` header.
    Absent,
}

impl From<Option<Header>> for ImplHeader {
    fn from(value: Option<Header>) -> Self {
        match value {
            Some(header) => Self::Found(header),
            None => Self::Absent,
        }
    }
}

impl From<ImplHeader> for Option<Header> {
    fn from(value: ImplHeader) -> Self {
        match value {
            ImplHeader::Found(header) => Some(header),
            ImplHeader::Absent => None,
        }
    }
}

/// Result of looking up a uniquely declared local struct or enum by name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum UniqueDeclaration {
    /// Declared exactly once at this position.
    Unique(Position),
    /// Undeclared or declared more than once.
    Absent,
}

impl From<Option<Position>> for UniqueDeclaration {
    fn from(value: Option<Position>) -> Self {
        match value {
            Some(position) => Self::Unique(position),
            None => Self::Absent,
        }
    }
}

impl From<UniqueDeclaration> for Option<Position> {
    fn from(value: UniqueDeclaration) -> Self {
        match value {
            UniqueDeclaration::Unique(position) => Some(position),
            UniqueDeclaration::Absent => None,
        }
    }
}

/// How far the reading of an `impl`'s header has come.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Opening {
    /// Before its `impl` keyword.
    Before,
    /// In the header, after the keyword.
    Header,
    /// At its body: the header is read.
    Body,
}
