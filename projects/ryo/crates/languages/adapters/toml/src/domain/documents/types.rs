//! The types of the `documents` concept: plain data, public fields and derives, with no constructor and no inherent impl.

/// Whether an element can be a part of a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Keyness {
    /// It can: a bare key or a one-line quoted one.
    Part,
    /// It cannot.
    Other,
}

/// The two kinds of table header that can change the owner of subsequent keys.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Header {
    /// Standard table header.
    Table(ryo_language::Position),
    /// Array-of-tables member header.
    Member(ryo_language::Position),
}

/// A document operation borrowing its caller's selected worker kit.
#[derive(Debug)]
pub(crate) struct DocumentReader<'i, I> {
    /// The requesting worker's instrumentation.
    pub(crate) instruments: &'i I,
}
