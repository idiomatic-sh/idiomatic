//! Opaque shard job batch (`CrossFileJobs`) and tagged answer accumulator (`JobAnswers`).

use crate::cross_file::errors::CrossFileError;
use crate::cross_file::types::{CrossFileAnswer, ShardCount, ShardOrdinal};
use core::fmt;
use ryo_table::{Count, Tables};

/// Callback signature invoked by [`CrossFileJobs::run_shard`].
type ShardRunner<'r, S> =
    dyn Fn(ShardOrdinal, ShardCount) -> Result<JobAnswers<S>, CrossFileError> + Sync + 'r;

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
pub struct CrossFileJobs<'r, S>
where
    S: Tables,
{
    /// Number of nonempty program groups in this call.
    group_count: Count,
    /// Total registered work before closed filtering (used for parallel threshold decisions).
    registered_work: Count,
    /// Interleaved shard runner closure.
    runner: &'r ShardRunner<'r, S>,
}

impl<S> fmt::Debug for CrossFileJobs<'_, S>
where
    S: Tables,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(CrossFileJobs))
            .field(stringify!(group_count), &self.group_count)
            .field(stringify!(registered_work), &self.registered_work)
            .finish_non_exhaustive()
    }
}

impl<'r, S> CrossFileJobs<'r, S>
where
    S: Tables,
{
    /// Constructs an opaque job batch inside the crate.
    #[must_use = "Pass CrossFileJobs to CrossFileSpread::spread."]
    pub(crate) const fn new(
        group_count: Count,
        registered_work: Count,
        runner: &'r ShardRunner<'r, S>,
    ) -> Self {
        Self {
            group_count,
            registered_work,
            runner,
        }
    }

    /// Counts nonempty program groups so a spread driver bounds its shard count.
    #[must_use = "Use group_count to bound the number of interleaved shards."]
    pub const fn group_count(&self) -> Count {
        self.group_count
    }

    /// Returns total registered work including non-closed work for the parallel threshold check.
    #[must_use = "Compare registered_work against the parallel spread threshold."]
    pub const fn registered_work(&self) -> Count {
        self.registered_work
    }

    /// Executes program groups at interleaved `(ordinal, width)` and returns their tagged answers.
    ///
    /// # Errors
    ///
    /// Propagates [`CrossFileError`] if any rule budget read or shard evaluation fails.
    pub fn run_shard(
        &self,
        ordinal: ShardOrdinal,
        width: ShardCount,
    ) -> Result<JobAnswers<S>, CrossFileError> {
        (self.runner)(ordinal, width)
    }
}

/// Opaque tagged answer accumulator returned by [`CrossFileJobs::run_shard`] and
/// [`super::interface::CrossFileSpread::spread`].
pub struct JobAnswers<S>
where
    S: Tables,
{
    /// Tagged answers in shard completion order (sorted by `order` at the coordinator).
    entries: Vec<TaggedAnswer<S>>,
}

impl<S> fmt::Debug for JobAnswers<S>
where
    S: Tables,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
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
        Self::new()
    }
}

impl<S> JobAnswers<S>
where
    S: Tables,
{
    /// Starts an empty result accumulator before the first shard.
    #[must_use = "Append shard answers into this JobAnswers accumulator."]
    pub const fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    /// Appends another shard's tagged answers so the coordinator can restore original request order.
    pub fn append(&mut self, mut shard: Self) {
        self.entries.append(&mut shard.entries);
    }

    /// Records one tagged answer inside the crate.
    pub(crate) fn push_tagged(&mut self, order: Count, answer: CrossFileAnswer<S>) {
        self.entries.push(TaggedAnswer { order, answer });
    }

    /// Returns the number of accumulated rule answers.
    pub(crate) fn len(&self) -> Count {
        Count::from(self.entries.len())
    }

    /// Restores original coordinator order and yields the accumulated rule answers.
    pub(crate) fn into_ordered(mut self) -> Vec<CrossFileAnswer<S>> {
        self.entries.sort_by_key(|entry| entry.order);
        self.entries.into_iter().map(|entry| entry.answer).collect()
    }
}
