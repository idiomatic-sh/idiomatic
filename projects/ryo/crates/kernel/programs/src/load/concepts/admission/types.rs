//! Request-order classification and the dense worker list for shared preparation.
use crate::load::errors::RuleRefusal;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_plan::lower::types::WorkerRule;
use ryo_table::table::types::Count;

/// Pre-preparation classification for one non-observed rule in original request order.
#[derive(Debug)]
pub enum CandidateSlot {
    /// Already refused before shared preparation (parse, module, unplanned, or missing emit).
    Refused {
        /// Original request ordinal.
        rule: RuleOrdinal,
        /// Reason the rule was refused.
        refusal: RuleRefusal,
    },
    /// Planned rule with a written emit included in the shared preparation batch.
    Ready {
        /// Original request ordinal.
        rule: RuleOrdinal,
        /// Index into `Plan::rules`.
        plan_pos: Count,
        /// Dense worker ordinal and binding index within the shared batch.
        dense: Count,
    },
}

/// Partitioned request-order candidate slots paired with the dense workers to prepare together.
#[derive(Debug)]
pub struct ClassifiedCandidates {
    /// Pre-preparation slots in original request order.
    pub slots: Vec<CandidateSlot>,
    /// Worker descriptors passed to a single shared `Lower::logical` + `Prepare::prepare` call.
    pub workers: Vec<WorkerRule>,
}

/// Reverse reachability and absence-sensitive paths for one planned step.
#[derive(Debug, Default, Clone, Copy)]
pub(super) struct Reachability {
    /// Reachable from the written emit.
    pub(super) reached: PathMark,
    /// Reached through a file-local negative dependency.
    pub(super) negative_file: PathMark,
    /// Reached through a project-wide negative dependency.
    pub(super) negative_project: PathMark,
}

/// Reachability bit propagated from an emit or a negative operand.
#[derive(Debug, Default, Clone, Copy, Eq, PartialEq)]
pub(super) enum PathMark {
    /// No known path.
    #[default]
    Absent,
    /// The reverse walk reached this input.
    Present,
}
