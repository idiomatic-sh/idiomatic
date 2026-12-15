//! Traversal input schemas.
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Auxiliary readers passed into `subtree_class` when the primary input is non-empty.
pub(crate) struct SubtreeTables<'a, 'r, S>
where
    S: Tables + 'r,
{
    /// Parent-child edge relation reader.
    pub edges: &'a S::Reader<'r>,
    /// Node metadata relation reader.
    pub nodes: &'a S::Reader<'r>,
    /// Leaf token relation reader.
    pub leaves: &'a S::Reader<'r>,
}
