//! A spelling stays a byte range until a reader requests a dictionary cell.
use ryo_language::{ByteSpan, Position};

/// Name in the source or in this visit's composite string buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RustSpelling {
    /// Original byte range.
    Source(ByteSpan),
    /// Range in the composite name buffer.
    Derived {
        /// First byte in the name buffer.
        start: RustNameStart,
        /// Exclusive end of the name.
        end: RustNameStart,
    },
    /// No name was written.
    Missing,
}

/// Beginning of one composite name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RustNameStart(pub(crate) usize);

/// Storage for names assembled by requested relations.
#[derive(Debug, Default)]
pub(crate) struct Names {
    /// Generated text shared across relations.
    pub(crate) text: CompositeNames,
    /// Source names of local types sorted by spelling.
    pub(crate) declarations: Vec<TypeDeclaration>,
    /// Whether this file has been indexed.
    pub(crate) indexed: DeclarationState,
}

/// Composed paths and generated names.
#[derive(Default, Debug)]
pub(crate) struct CompositeNames(pub(crate) String);

/// A local type name and its declaration.
#[derive(Clone, Copy, Debug)]
pub(crate) struct TypeDeclaration {
    /// Exact identifier spelling.
    pub(crate) span: ByteSpan,
    /// Declaring item.
    pub(crate) at: Position,
}

/// Lazy declaration index lifecycle.
#[derive(Default, Debug, PartialEq, Eq)]
pub(crate) enum DeclarationState {
    /// No type lookup yet.
    #[default]
    Unbuilt,
    /// Declarations sorted by spelling.
    Sorted,
}
