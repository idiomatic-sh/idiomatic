//! Data types owned by the `job_scheduling` outbound port.

/// Ordered results produced by running one batch of jobs.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct JobResults<R>(pub(crate) Vec<R>);
