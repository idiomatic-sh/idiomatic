//! Inputs and destination for a single projection.

/// Gather distinct projections through the worker's selected grouping policy.
pub(crate) struct ProjectWriter<'a, Owner, Source, Writer>(
    /// Worker providing the grouping policy and observer.
    pub(super) &'a Owner,
    /// Open input columns.
    pub(super) &'a Source,
    /// Active destination of the selected rows.
    pub(super) &'a mut Writer,
);
