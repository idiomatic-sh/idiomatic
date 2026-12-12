//! Physical ownership of a ready base table.
/// Only a newly produced temporary is promoted to owned output.
pub(crate) enum BaseTable<T> {
    /// An upstream provider produced a temporary for the worker.
    Promote(T),
    /// A previously materialized table can be shared by reference.
    Lend(T),
    /// A borrowed relation with zero rows.
    Empty,
}
