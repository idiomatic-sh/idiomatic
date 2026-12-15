//! Observed native select inputs.
use ryo_table::{
    table::schema::ColumnNumber, worker_tables::interface::WorkerTablesServicePort as Tables,
};

/// Bucket-scanned reader paired with the logical column already filtered by the tree bucket index.
pub struct BucketedReader<'t, S: Tables + 't> {
    /// Opened reader over the bucket-filtered temporary table.
    pub reader: S::Reader<'t>,
    /// Logical column whose positive literal constraints are already satisfied by every row.
    pub column: ColumnNumber,
}

/// Outcome of scanning a native syntax tree kind/field bucket for a select input.
pub enum BucketedScan<'t, S: Tables> {
    /// Non-empty bucket rows materialized into `slot`.
    Matched(BucketedReader<'t, S>),
    /// Bucket scan succeeded with zero matching rows (no table allocated).
    Empty,
    /// Bucket scan declined; caller should read the input normally.
    Declined,
}

impl<'t, S: Tables + 't> std::fmt::Debug for BucketedReader<'t, S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BucketedReader")
            .field("column", &self.column)
            .finish_non_exhaustive()
    }
}
impl<'t, S: Tables + 't> std::fmt::Debug for BucketedScan<'t, S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Matched(reader) => f.debug_tuple("Matched").field(reader).finish(),
            Self::Empty => f.write_str("Empty"),
            Self::Declined => f.write_str("Declined"),
        }
    }
}
