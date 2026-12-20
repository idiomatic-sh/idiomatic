//! Visit row indexing plan and file-membership match verdict for project writing.
use ryo_table::table::types::Count;

/// Pre-validated visit row slices partitioned by requested `visit_rels` index.
pub(super) struct VisitRowPlan {
    /// Word slice offsets `[start..start+width)` matching each requested relation in `visit_rels`.
    pub(super) per_rel: Vec<Vec<Count>>,
    /// Total accepted rows written across all requested relations.
    pub(super) rows: Count,
}

/// Whether one staged visit row belongs to the visited inventory file.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum VisitFileMatch {
    /// Every file-typed column matches the visited file (or null/`NO_FILE`).
    Matches,
    /// At least one file-typed column targets a different inventory file.
    OtherFile,
}

/// Ordered partial-read records drained from a [`crate::cross_file::concepts::project_collect::types::ProjectRowCollector`].
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CollectedPartials(pub Vec<crate::cross_file::types::CollectedPartial>);

impl core::ops::Deref for CollectedPartials {
    type Target = Vec<crate::cross_file::types::CollectedPartial>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for CollectedPartials {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl AsRef<[crate::cross_file::types::CollectedPartial]> for CollectedPartials {
    fn as_ref(&self) -> &[crate::cross_file::types::CollectedPartial] {
        &self.0
    }
}

impl IntoIterator for CollectedPartials {
    type Item = crate::cross_file::types::CollectedPartial;
    type IntoIter = std::vec::IntoIter<crate::cross_file::types::CollectedPartial>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

/// Packed closed project relation blocks keyed by [`ryo_relations::catalog::types::Relation`].
#[repr(transparent)]
#[derive(Debug)]
pub struct PackedProjectTables<P>(
    pub std::collections::BTreeMap<ryo_relations::catalog::types::Relation, P>,
);

impl<P> Default for PackedProjectTables<P> {
    fn default() -> Self {
        Self(std::collections::BTreeMap::new())
    }
}

impl<P> core::ops::Deref for PackedProjectTables<P> {
    type Target = std::collections::BTreeMap<ryo_relations::catalog::types::Relation, P>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<P> core::ops::DerefMut for PackedProjectTables<P> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl<P> IntoIterator for PackedProjectTables<P> {
    type Item = (ryo_relations::catalog::types::Relation, P);
    type IntoIter =
        std::collections::btree_map::IntoIter<ryo_relations::catalog::types::Relation, P>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}
