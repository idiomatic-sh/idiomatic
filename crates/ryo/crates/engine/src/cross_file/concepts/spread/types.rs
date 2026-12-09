//! Opaque shard job batch (`CrossFileJobs`) and tagged answer accumulator (`JobAnswers`).

use crate::cross_file::errors::CrossFileError;
use crate::cross_file::types::{CrossFileAnswer, ShardCount, ShardOrdinal};
use core::fmt;
use ryo_table::{Count, Tables};

/// Callback signature invoked by [`CrossFileJobs::run_shard`].
// ignore: idiomatic.arch/no-dyn-trait - opaque CrossFileJobs<'r, S> in engine/api.txt erases CrossFileEnv under forbid(unsafe_code)
pub(crate) type ShardRunner<'r, S> =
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

/// Internal backing storage for [`CrossFileJobs`].
pub(crate) struct CrossFileJobsState<'r, S>
where
    S: Tables,
{
    /// Number of nonempty program groups in this call.
    pub group_count: Count,
    /// Total registered work before closed filtering (used for parallel threshold decisions).
    pub registered_work: Count,
    /// Interleaved shard runner closure.
    pub runner: &'r ShardRunner<'r, S>,
}

/// Opaque cross-file job batch handed to [`super::interface::CrossFileSpread::spread`].
pub struct CrossFileJobs<'r, S>
where
    S: Tables,
{
    /// Internal job batch state.
    inner: CrossFileJobsState<'r, S>,
}

impl<S> fmt::Debug for CrossFileJobs<'_, S>
where
    S: Tables,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(CrossFileJobs))
            .field(stringify!(group_count), &self.inner.group_count)
            .field(stringify!(registered_work), &self.inner.registered_work)
            .finish_non_exhaustive()
    }
}

impl<'r, S> From<CrossFileJobsState<'r, S>> for CrossFileJobs<'r, S>
where
    S: Tables,
{
    fn from(inner: CrossFileJobsState<'r, S>) -> Self {
        Self { inner }
    }
}

impl<'r, S> AsRef<CrossFileJobsState<'r, S>> for CrossFileJobs<'r, S>
where
    S: Tables,
{
    fn as_ref(&self) -> &CrossFileJobsState<'r, S> {
        &self.inner
    }
}

/// Internal backing storage for [`JobAnswers`].
pub(crate) struct JobAnswersState<S>
where
    S: Tables,
{
    /// Tagged answers in shard completion order (sorted by `order` at the coordinator).
    pub entries: Vec<TaggedAnswer<S>>,
}

/// Opaque tagged answer accumulator returned by [`CrossFileJobs::run_shard`] and
/// [`super::interface::CrossFileSpread::spread`].
pub struct JobAnswers<S>
where
    S: Tables,
{
    /// Internal accumulator state.
    inner: JobAnswersState<S>,
}

impl<S> fmt::Debug for JobAnswers<S>
where
    S: Tables,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(JobAnswers))
            .field(stringify!(entries), &self.inner.entries.len())
            .finish()
    }
}

impl<S> Default for JobAnswers<S>
where
    S: Tables,
{
    fn default() -> Self {
        Self {
            inner: JobAnswersState {
                entries: Vec::new(),
            },
        }
    }
}

impl<S> From<JobAnswersState<S>> for JobAnswers<S>
where
    S: Tables,
{
    fn from(inner: JobAnswersState<S>) -> Self {
        Self { inner }
    }
}

impl<S> From<JobAnswers<S>> for JobAnswersState<S>
where
    S: Tables,
{
    fn from(value: JobAnswers<S>) -> Self {
        value.inner
    }
}

impl<S> AsRef<JobAnswersState<S>> for JobAnswers<S>
where
    S: Tables,
{
    fn as_ref(&self) -> &JobAnswersState<S> {
        &self.inner
    }
}

impl<S> AsMut<JobAnswersState<S>> for JobAnswers<S>
where
    S: Tables,
{
    fn as_mut(&mut self) -> &mut JobAnswersState<S> {
        &mut self.inner
    }
}
