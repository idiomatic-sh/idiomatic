//! Shared per-file rule dispatch contexts, queued frontiers, and populated project layouts.

use crate::scan::concepts::crossing_origins::types::CarriedInput;
use crate::scan::concepts::file_relations::types::NamedReadResult;
use crate::scan::concepts::file_visit::types::GroupKey;
use crate::scan::concepts::outcomes::types::{BindingPlace, PartialRead};
use crate::scan::errors::FileRefusal;
use crate::scan::types::{FileBytes, RequestPlace, ScanFile};
use crate::screen::types::Verdict;
use rustc_hash::FxHashMap;
use ryo_language::WalkEngine;
use ryo_relations::{LanguageName, RelationName};
use ryo_table::{Count, Tables};
use ryo_tree::Presence;

/// Pending frontier queued during evaluation and emitted immediately after `Carry`.
pub(crate) struct QueuedFrontier {
    /// Canonical binding place.
    pub binding: BindingPlace,
    /// Request ordinal.
    pub request: RequestPlace,
    /// Stored frontier status.
    pub kind: QueuedFrontierKind,
}

/// Owned payload of a queued frontier.
pub(crate) enum QueuedFrontierKind {
    /// Carried crossing inputs plus partial reads.
    Rows {
        /// Crossing inputs in cut order.
        inputs: Vec<CarriedInput>,
        /// Dependent partial reads.
        partial: Vec<PartialRead>,
    },
    /// Proved empty with partial reads.
    Empty {
        /// Dependent partial reads.
        partial: Vec<PartialRead>,
    },
    /// Syntax rejected.
    SyntaxRejected,
    /// Rule refused.
    Refused(FileRefusal),
}

/// Populated project layouts and their partial reads for one file visit.
pub(crate) struct PopulatedLayouts<T> {
    /// Filled project tables indexed by layout ordinal then relation name.
    pub tables: FxHashMap<Count, FxHashMap<RelationName, T>>,
    /// Per-layout partial reads.
    pub partials: FxHashMap<Count, Vec<PartialRead>>,
    /// Accumulated `visit_projects` counter across all populated layouts.
    pub visit_projects: Count,
}

/// Shared read-only per-file inputs for evaluating individual enabled rules.
pub(crate) struct RuleLoopContext<'a, S, P>
where
    S: Tables,
{
    /// File request being evaluated.
    pub file: &'a ScanFile<'a, P>,
    /// File raw bytes.
    pub source_bytes: FileBytes<'a>,
    /// Whether syntax recovery left the file incomplete.
    pub syntax_rejected: Presence,
    /// Active language walk engine.
    pub walk_engine: Option<&'a dyn WalkEngine>,
    /// Producing language name.
    pub language_name: &'a LanguageName,
    /// Initial binding refusals keyed by enabled rule index.
    pub initial_refusals: &'a FxHashMap<Count, FileRefusal>,
    /// Screening verdicts in enabled-rule order.
    pub verdicts: &'a [Verdict],
    /// Populated project layouts for this file.
    pub populated: &'a PopulatedLayouts<S::Table>,
    /// Named relation reads keyed by prepared group.
    pub group_named: &'a FxHashMap<GroupKey, NamedReadResult<S::Table>>,
    /// Empty fallback table map.
    pub empty_map: &'a FxHashMap<RelationName, S::Table>,
    /// Empty fallback error map.
    pub empty_err_map: &'a FxHashMap<RelationName, FileRefusal>,
}
