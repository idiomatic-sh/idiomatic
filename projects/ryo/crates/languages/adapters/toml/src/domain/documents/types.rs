//! The types of the `documents` concept: plain data, public fields and derives, with no constructor and no inherent impl.
use ryo_language::Position;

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
    Table(Position),
    /// Array-of-tables member header.
    Member(Position),
}
