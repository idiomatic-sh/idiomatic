//! Inputs and destination for a single projection.

/// Gather distinct projections through the worker's selected grouping policy.
pub(crate) struct ProjectWriter<'a, Owner, Source, Writer>(
    /// Worker providing the grouping policy and observer.
    pub(crate) &'a Owner,
    /// Open input columns.
    pub(crate) &'a Source,
    /// Active destination of the selected rows.
    pub(crate) &'a mut Writer,
);
