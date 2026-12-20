//! Visit row indexing plan and file-membership match verdict for project writing.
use crate::cross_file::types::CollectedPartial;
use ryo_relations::catalog::types::Relation;
use ryo_table::table::types::Count;
use std::collections::BTreeMap;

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
pub struct CollectedPartials(pub Vec<CollectedPartial>);

/// Packed closed project relation blocks keyed by [`ryo_relations::catalog::types::Relation`].
#[repr(transparent)]
#[derive(Debug)]
pub struct PackedProjectTables<P>(pub BTreeMap<Relation, P>);
