//! Opaque shard job batch (`CrossFileJobs`) and tagged answer accumulator (`JobAnswers`).
use crate::cross_file::types::CrossFileAnswer;
use core::fmt::{Debug, Formatter, Result as FmtResult};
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

/// Opaque cross-file job batch handed to [`super::interface::CrossFileSpread::spread`].
pub struct CrossFileJobs<R> {
    /// Number of nonempty program groups in this call.
    pub(crate) group_count: Count,
    /// Total registered work before closed filtering (used for parallel threshold decisions).
    pub(crate) registered_work: Count,
    /// Interleaved shard runner closure.
    pub(crate) runner: R,
}

impl<R> Debug for CrossFileJobs<R> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(CrossFileJobs))
            .field(stringify!(group_count), &self.group_count)
            .field(stringify!(registered_work), &self.registered_work)
            .finish_non_exhaustive()
    }
}

/// Opaque tagged answer accumulator returned by [`CrossFileJobs::run_shard`] and
/// [`super::interface::CrossFileSpread::spread`].
pub struct JobAnswers<S>
where
    S: Tables,
{
    /// Tagged answers in shard completion order (sorted by `order` at the coordinator).
    pub(crate) entries: Vec<TaggedAnswer<S>>,
}

impl<S> Debug for JobAnswers<S>
where
    S: Tables,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(JobAnswers))
            .field(stringify!(entries), &self.entries.len())
            .finish()
    }
}

impl<S> Default for JobAnswers<S>
where
    S: Tables,
{
    fn default() -> Self {
        Self {
            entries: Vec::new(),
        }
    }
}
