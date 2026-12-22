//! The types of the `imports` concept: plain data, public fields and derives, with no constructor
//! and no inherent impl.
use crate::domain::spelling::types::RustSpelling;

/// What a `use` tree names so far: the path down to it, and the last name on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Imported {
    /// The path, its segments joined with `::`.
    pub target: RustSpelling,
    /// The last segment of the path, which is the name it binds unless it is renamed.
    pub last: RustSpelling,
}

/// Whether a path of a `use` starts at the root of the crates, with `::`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Rooting {
    /// It does: `use ::std;`.
    Absolute,
    /// It does not.
    Relative,
}

/// How the path of a `use` ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Ending {
    /// On a name.
    Name,
    /// On a glob.
    Glob,
}

/// What a leaf of a `use` tree brings in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Import {
    /// The name it binds.
    pub binding: RustSpelling,
    /// The path it imports, its segments joined with `::`.
    pub target: RustSpelling,
}

/// Result of resolving one leaf of a `use` tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LeafImport {
    /// The leaf binds and imports this target.
    Bound(Import),
    /// The leaf names nothing.
    Absent,
}

impl From<Option<Import>> for LeafImport {
    fn from(value: Option<Import>) -> Self {
        match value {
            Some(import) => Self::Bound(import),
            None => Self::Absent,
        }
    }
}

impl From<LeafImport> for Option<Import> {
    fn from(value: LeafImport) -> Self {
        match value {
            LeafImport::Bound(import) => Some(import),
            LeafImport::Absent => None,
        }
    }
}

/// Operations for joining the segments of one import path.
pub(crate) struct ImportSpelling<N, A> {
    /// Assemble the spelling in the file symbol table.
    pub(crate) names: N,
    /// Follow the syntax tree to each segment.
    pub(crate) navigation: A,
}
