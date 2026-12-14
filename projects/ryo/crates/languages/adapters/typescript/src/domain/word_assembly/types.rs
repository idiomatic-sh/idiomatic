//! Offsets within an in-progress name.

/// Position inside `WordSink`'s scratch buffer where a composite name began.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct NameMark(pub usize);
