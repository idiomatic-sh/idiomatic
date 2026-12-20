//! Data types for file-anchoring rules, base scopes, and per-file slice eligibility.

use ryo_relations::catalog::types::Relation;

/// Anchor cell classes that tie a row to one file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnchorMode {
    /// Ordinary locality: node, file, and span cells stay within one file.
    Ordinary,
    /// Per-file slicing: only node and file cells anchor rows to one file.
    Sliced,
}

/// Whether a cell kind, column, or shape anchors rows to one file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnchorStatus {
    /// Anchors rows to a single file under the active mode.
    Anchored,
    /// Does not anchor rows to a single file.
    Free,
}

/// Scope of a base step under an active slice set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BaseScope {
    /// Base reads file-scoped or sliced rows.
    Local,
    /// Base reads project-wide rows.
    Wide,
}

/// Whether a base step is a hosted relation carrying at least one file column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostedFileColumns {
    /// Hosted base carries at least one file column.
    HasFileColumn,
    /// Not a file-carrying hosted base.
    NoFileColumn,
}

/// Whether every base step of a rule is project-held, hosted, or `filesystem.file`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScopeOnly {
    /// Every base is project-held, hosted, or `filesystem.file` (at least one base present).
    Yes,
    /// At least one file-scoped non-inventory base exists, or no bases exist.
    No,
}

/// Whether any file-hosted base step remains cross-file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnslicedHost {
    /// At least one file-hosted base is cross-file.
    Present,
    /// Every file-hosted base is file-local (or none exist).
    Absent,
}

/// Whether every held project relation has one file key column and no tree-only columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeldShape {
    /// Every held relation is keyed by a single `File` column with no `Node` or `Span`.
    FileKeyed,
    /// At least one held relation cannot be sliced per file.
    Unsliceable,
}

/// Whether a step transitively reads one of the held project relations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeldRead {
    /// Reads a held project relation directly or transitively.
    ReadsHeld,
    /// Does not read any held project relation.
    Independent,
}

/// Distinct project-scoped catalog relations in step encounter order.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProjectRelations(pub Vec<Relation>);
