//! The types of the `patterns` concept: plain data, public fields and derives, with no constructor and no inherent impl.

/// The role of a pattern element under its parent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PatternRole {
    /// What the parent holds: its alternatives, terms, contents or quantified term.
    Body,
    /// The low end of a range.
    Min,
    /// The high end of a range.
    Max,
}

/// Whether a file contains a regex carrier requiring lazy pattern parsing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CarrierPresence {
    /// No regex literal or `RegExp(...)` constructor call was found.
    Absent,
    /// At least one carrier was found.
    Present,
}

/// Detects regex constructors and literal carriers using the walk's source reader.
#[derive(Debug)]
pub(crate) struct CarrierReader<T> {
    /// Handles byte prefixes that are not valid UTF-8.
    pub(crate) trees: T,
}
