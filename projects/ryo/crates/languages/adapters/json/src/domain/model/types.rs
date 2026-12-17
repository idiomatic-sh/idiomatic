//! The `model` concept's types: what a file keeps for its readers, and what a container counts.

use ryo_language::Integer;
use ryo_language::Offset;

/// What is worked out of a file once, when it is walked: the place of every member among the
/// members of its object and of every value among the values of its array, plus the byte offsets
/// where each line starts, so that fillers never recount siblings or reallocate line tables.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct JsonModel {
    /// The place of each element among those of its container, by the position of the element;
    /// zero for an element that is in no container.
    pub(crate) places: Vec<Integer>,
    /// The byte offset where each line of the file begins, cleared and refilled lazily per file.
    pub(crate) line_starts: Vec<Offset>,
}

/// What a container counts the places of: the members of an object, the values of an array.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Counted {
    /// The members of an object.
    Members,
    /// The values of an array.
    Values,
}
