//! Bind a projection to a worker, an open source and a destination.

/// The selected projection borrows its worker and both table ports only while active.
#[derive(Clone, Copy, Debug, Default)]
pub struct ProjectWriter<Owner = (), Source = (), Writer = ()>(
    /// Worker providing the grouping policy and observer.
    pub(super) Owner,
    /// Open input columns.
    pub(super) Source,
    /// Active destination of the selected rows.
    pub(super) Writer,
);
