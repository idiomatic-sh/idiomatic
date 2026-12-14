//! The types of the `imports` concept: plain data, public fields and derives, with no constructor
//! and no inherent impl.

/// What a `use` tree names so far: the path down to it, and the last name on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Imported {
    /// The path, its segments joined with `::`.
    pub target: ryo_language::Symbol,
    /// The last segment of the path, which is the name it binds unless it is renamed.
    pub last: ryo_language::Symbol,
}

/// Whether a path of a `use` starts at the root of the crates, with `::`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Rooting {
    /// It does: `use ::std;`.
    Absolute,
    /// It does not.
    Relative,
}

/// How the path of a `use` ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ending {
    /// On a name.
    Name,
    /// On a glob.
    Glob,
}

/// What a leaf of a `use` tree brings in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Import {
    /// The name it binds.
    pub binding: ryo_language::Symbol,
    /// The path it imports, its segments joined with `::`.
    pub target: ryo_language::Symbol,
}

/// Assemble paths and resolve special import spellings in the same symbol table.
#[derive(Debug)]
pub(crate) struct ImportNames<N, T> {
    /// Composite path construction.
    pub(crate) names: N,
    /// Per-file symbol storage.
    pub(crate) table: T,
}
