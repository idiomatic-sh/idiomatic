//! Plain data types and closed instrumentation vocabularies for the `scheduler` outbound port.
use super::constants::{
    COUNT_JOBS_IN, COUNT_WORKERS_OUT, OUTCOME_NO_WORKERS, OUTCOME_RAN, OUTCOME_UNAVAILABLE,
    POINT_SCHEDULER_JOB, POINT_SCHEDULER_OFF_OWNER_JOB, POINT_SCHEDULER_ON_OWNER,
    POINT_SCHEDULER_SPREAD,
};
use core::fmt::{Display, Formatter, Result as FmtResult};
use core::ops::{Deref, DerefMut};
use core::slice::Iter as SliceIter;
use instrumentation::{CountName, OutcomeName, PointName};
use std::vec::IntoIter as VecIntoIter;

/// Number of workers requested by the caller (`0` asks for the runtime's default core count).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct WorkersAsked(pub u32);

impl From<u32> for WorkersAsked {
    #[inline]
    fn from(value: u32) -> Self {
        Self(value)
    }
}

impl From<WorkersAsked> for u32 {
    #[inline]
    fn from(value: WorkersAsked) -> Self {
        value.0
    }
}

impl Display for WorkersAsked {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        write!(f, "{}", self.0)
    }
}

/// Effective worker count started by a scheduler adapter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct WorkerCount(pub u32);

impl From<u32> for WorkerCount {
    #[inline]
    fn from(value: u32) -> Self {
        Self(value)
    }
}

impl From<WorkerCount> for u32 {
    #[inline]
    fn from(value: WorkerCount) -> Self {
        value.0
    }
}

impl Display for WorkerCount {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        write!(f, "{}", self.0)
    }
}

/// Number of jobs submitted in one batch.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct JobCount(pub u32);

impl From<u32> for JobCount {
    #[inline]
    fn from(value: u32) -> Self {
        Self(value)
    }
}

impl From<JobCount> for u32 {
    #[inline]
    fn from(value: JobCount) -> Self {
        value.0
    }
}

impl Display for JobCount {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        write!(f, "{}", self.0)
    }
}

/// Zero-based job ordinal (`0..count`) handed to a job callback.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct JobNumber(pub u32);

impl From<u32> for JobNumber {
    #[inline]
    fn from(value: u32) -> Self {
        Self(value)
    }
}

impl From<JobNumber> for u32 {
    #[inline]
    fn from(value: JobNumber) -> Self {
        value.0
    }
}

impl Display for JobNumber {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        write!(f, "{}", self.0)
    }
}

/// Ordered batch of jobs submitted to [`super::interface::SpreadRunServicePort::spread`].
#[repr(transparent)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ScheduledJobs<J>(pub Vec<J>);

impl<J> Default for ScheduledJobs<J> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<J> Deref for ScheduledJobs<J> {
    type Target = Vec<J>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<J> DerefMut for ScheduledJobs<J> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl<J> From<Vec<J>> for ScheduledJobs<J> {
    fn from(value: Vec<J>) -> Self {
        Self(value)
    }
}

impl<J> From<ScheduledJobs<J>> for Vec<J> {
    fn from(value: ScheduledJobs<J>) -> Self {
        value.0
    }
}

impl<J> FromIterator<J> for ScheduledJobs<J> {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = J>,
    {
        Self(iter.into_iter().collect())
    }
}

impl<J> IntoIterator for ScheduledJobs<J> {
    type Item = J;
    type IntoIter = VecIntoIter<J>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a, J> IntoIterator for &'a ScheduledJobs<J> {
    type Item = &'a J;
    type IntoIter = SliceIter<'a, J>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

/// Ordered results returned by [`super::interface::SchedulerOutboundPort`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Spread<T> {
    /// One answer per submitted job, in deterministic job-index order.
    pub values: Vec<T>,
}

/// One numbered job result buffered on a worker thread before deterministic index-order assembly.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct IndexedOutcome<T> {
    /// Zero-based job index preserving input ordering.
    pub job: JobNumber,
    /// Value returned by the worker for `job`.
    pub value: T,
}

/// Static dispatch over the workflow's selected scheduler adapters without trait objects.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SelectedScheduler<S, R> {
    /// Single-threaded sequential scheduler adapter.
    Sequential(S),
    /// Multi-worker Rayon pool scheduler adapter.
    Rayon(R),
    /// Explicitly unavailable scheduler failing every dispatch with `reason`.
    Unavailable(SchedulerFailure),
}

/// Diagnostic text explaining why a worker pool could not be created or used.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct SchedulerFailure(pub String);

impl From<String> for SchedulerFailure {
    #[inline]
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<SchedulerFailure> for String {
    #[inline]
    fn from(value: SchedulerFailure) -> Self {
        value.0
    }
}

impl AsRef<str> for SchedulerFailure {
    #[inline]
    fn as_ref(&self) -> &str {
        self.0.as_str()
    }
}

impl Display for SchedulerFailure {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(self.0.as_str())
    }
}

/// Closed vocabulary of `scheduler` measuring points mapped to `instrumentation::PointName`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum SchedulerPoint {
    /// `scheduler.spread`.
    Spread,
    /// `scheduler.job`.
    Job,
    /// `scheduler.off_owner_job`.
    OffOwnerJob,
    /// `scheduler.on_owner`.
    OnOwner,
}

impl From<SchedulerPoint> for PointName {
    fn from(value: SchedulerPoint) -> Self {
        match value {
            SchedulerPoint::Spread => {
                const { instrumentation::point_literal(POINT_SCHEDULER_SPREAD) }
            }
            SchedulerPoint::Job => const { instrumentation::point_literal(POINT_SCHEDULER_JOB) },
            SchedulerPoint::OffOwnerJob => {
                const { instrumentation::point_literal(POINT_SCHEDULER_OFF_OWNER_JOB) }
            }
            SchedulerPoint::OnOwner => {
                const { instrumentation::point_literal(POINT_SCHEDULER_ON_OWNER) }
            }
        }
    }
}

/// Closed vocabulary of `scheduler` measurement count names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum SchedulerCount {
    /// Jobs submitted to `spread`.
    JobsIn,
    /// Worker slots activated for `spread`.
    WorkersOut,
}

impl From<SchedulerCount> for CountName {
    fn from(value: SchedulerCount) -> Self {
        match value {
            SchedulerCount::JobsIn => const { instrumentation::count_literal(COUNT_JOBS_IN) },
            SchedulerCount::WorkersOut => {
                const { instrumentation::count_literal(COUNT_WORKERS_OUT) }
            }
        }
    }
}

/// Closed vocabulary of `scheduler` outcomes mapped to `instrumentation::OutcomeName`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum SchedulerOutcome {
    /// Work completed cleanly.
    Ran,
    /// No worker was available.
    NoWorkers,
    /// Worker pool was unavailable.
    Unavailable,
}

impl From<SchedulerOutcome> for OutcomeName {
    fn from(value: SchedulerOutcome) -> Self {
        match value {
            SchedulerOutcome::Ran => const { instrumentation::outcome_literal(OUTCOME_RAN) },
            SchedulerOutcome::NoWorkers => {
                const { instrumentation::outcome_literal(OUTCOME_NO_WORKERS) }
            }
            SchedulerOutcome::Unavailable => {
                const { instrumentation::outcome_literal(OUTCOME_UNAVAILABLE) }
            }
        }
    }
}
