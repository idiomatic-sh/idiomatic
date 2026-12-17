//! Project paths and their positions.
/// The place of a file among the files the run lists, in the order of their numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FilePlace(pub usize);

/// A path a specifier may name, from the repository root, its `.` and `..` parts gone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Candidate(pub Box<str>);
