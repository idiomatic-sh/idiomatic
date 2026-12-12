//! The types of the `implementations` concept: plain data, public fields and derives, with no constructor and no inherent impl.

/// The header of an `impl`: its name, and where it is written, from its `impl` keyword to its body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Header {
    /// The header without its generics and where clause, single-spaced.
    pub name: ryo_language::Symbol,
    /// Where it starts.
    pub from: ryo_language::Offset,
    /// Where it ends.
    pub to: ryo_language::Offset,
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

/// A file operation borrowing the requesting worker's kit.
#[derive(Debug)]
pub(crate) struct ImplementationNames<'i, I> {
    /// Instruments selected by the provider.
    pub(crate) instruments: &'i I,
}
