//! Opaque shard job batch (`CrossFileJobs`) and tagged answer accumulator (`JobAnswers`).
use crate::cross_file::types::CrossFileAnswer;
use ryo_table::table::types::Count;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Tagged cross-file answer preserving its original coordinator request/rule order across shards.
pub(crate) struct TaggedAnswer<S>
where
    S: Tables,
{
    /// Original dense work order index assigned before grouping.
    pub order: Count,
    /// Produced cross-file rule answer.
    pub answer: CrossFileAnswer<S>,
}

/// Size of a call's batch, used to select its parallelism.
#[derive(Clone, Copy, Debug)]
pub struct CrossFileJobs {
    /// Number of nonempty program groups.
    pub group_count: Count,
    /// All registered work, including rules outside closed evaluation.
    pub registered_work: Count,
}

/// Opaque tagged answer accumulator merged at the coordinator.
pub struct JobAnswers<S>
where
    S: Tables,
{
    /// Tagged answers in shard completion order (sorted by `order` at the coordinator).
    pub(crate) entries: Vec<TaggedAnswer<S>>,
}
