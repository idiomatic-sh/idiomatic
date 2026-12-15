//! Observed native select inputs.
use ryo_table::{
    table::schema::ColumnNumber, worker_tables::interface::WorkerTablesServicePort as Tables,
};

/// Bucket-scanned reader paired with the logical column already filtered by the tree bucket index.
pub(crate) struct BucketedReader<'t, S: Tables + 't> {
    /// Opened reader over the bucket-filtered temporary table.
    pub reader: S::Reader<'t>,
    /// Logical column whose positive literal constraints are already satisfied by every row.
    pub column: ColumnNumber,
}

/// Outcome of scanning a native syntax tree kind/field bucket for a select input.
pub(crate) enum BucketedScan<'t, S: Tables> {
    /// Non-empty bucket rows materialized into `slot`.
    Matched(BucketedReader<'t, S>),
    /// Bucket scan succeeded with zero matching rows (no table allocated).
    Empty,
    /// Bucket scan declined; caller should read the input normally.
    Declined,
}
