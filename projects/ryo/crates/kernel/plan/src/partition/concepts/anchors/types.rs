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

impl core::ops::Deref for ProjectRelations {
    type Target = Vec<Relation>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for ProjectRelations {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<Relation>> for ProjectRelations {
    fn from(value: Vec<Relation>) -> Self {
        Self(value)
    }
}

impl From<ProjectRelations> for Vec<Relation> {
    fn from(value: ProjectRelations) -> Self {
        value.0
    }
}

impl AsRef<[Relation]> for ProjectRelations {
    fn as_ref(&self) -> &[Relation] {
        &self.0
    }
}

impl PartialEq<Vec<Relation>> for ProjectRelations {
    fn eq(&self, other: &Vec<Relation>) -> bool {
        self.0 == *other
    }
}

impl<const N: usize> PartialEq<[Relation; N]> for ProjectRelations {
    fn eq(&self, other: &[Relation; N]) -> bool {
        self.0.as_slice() == other.as_slice()
    }
}

impl IntoIterator for ProjectRelations {
    type Item = Relation;
    type IntoIter = std::vec::IntoIter<Relation>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a ProjectRelations {
    type Item = &'a Relation;
    type IntoIter = std::slice::Iter<'a, Relation>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a> IntoIterator for &'a mut ProjectRelations {
    type Item = &'a mut Relation;
    type IntoIter = std::slice::IterMut<'a, Relation>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter_mut()
    }
}

impl FromIterator<Relation> for ProjectRelations {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = Relation>,
    {
        Self(iter.into_iter().collect())
    }
}

impl Extend<Relation> for ProjectRelations {
    fn extend<T>(&mut self, iter: T)
    where
        T: IntoIterator<Item = Relation>,
    {
        self.0.extend(iter);
    }
}
