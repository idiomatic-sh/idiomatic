//! Project paths and their positions.
use ryo_language::FileId;

/// The place of a file among the files the run lists, in the order of their numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FilePlace(pub usize);

/// A path a specifier may name, from the repository root, its `.` and `..` parts gone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Candidate(pub Box<str>);

/// Normalized repository-relative path candidate, or `EscapesRoot` if `..` leaves the root.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum NormalizedCandidate {
    /// Valid normalized candidate within the repository root.
    WithinRoot(Candidate),
    /// Relative traversal escaped above the repository root.
    EscapesRoot,
}

impl From<Option<Candidate>> for NormalizedCandidate {
    fn from(value: Option<Candidate>) -> Self {
        match value {
            Some(candidate) => Self::WithinRoot(candidate),
            None => Self::EscapesRoot,
        }
    }
}

impl From<NormalizedCandidate> for Option<Candidate> {
    fn from(value: NormalizedCandidate) -> Self {
        match value {
            NormalizedCandidate::WithinRoot(candidate) => Some(candidate),
            NormalizedCandidate::EscapesRoot => None,
        }
    }
}

/// File matched while probing TypeScript/JavaScript extensions and index files, or `Missing`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ProbedFile {
    /// Matched repository file identifier.
    Found(FileId),
    /// No file in the repository matched the probed candidate.
    Missing,
}

impl From<Option<FileId>> for ProbedFile {
    fn from(value: Option<FileId>) -> Self {
        match value {
            Some(file) => Self::Found(file),
            None => Self::Missing,
        }
    }
}

impl From<ProbedFile> for Option<FileId> {
    fn from(value: ProbedFile) -> Self {
        match value {
            ProbedFile::Found(file) => Some(file),
            ProbedFile::Missing => None,
        }
    }
}
