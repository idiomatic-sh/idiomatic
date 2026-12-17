//! The types of the `imports` concept: plain data, public fields and derives, with no constructor
//! and no inherent impl.
use ryo_language::Symbol;

/// What a `use` tree names so far: the path down to it, and the last name on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Imported {
    /// The path, its segments joined with `::`.
    pub target: Symbol,
    /// The last segment of the path, which is the name it binds unless it is renamed.
    pub last: Symbol,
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
    pub binding: Symbol,
    /// The path it imports, its segments joined with `::`.
    pub target: Symbol,
}

/// Operations for joining the segments of one import path.
pub(crate) struct ImportSpelling<N, A> {
    /// Assemble the spelling in the file symbol table.
    pub(crate) names: N,
    /// Follow the syntax tree to each segment.
    pub(crate) navigation: A,
}
