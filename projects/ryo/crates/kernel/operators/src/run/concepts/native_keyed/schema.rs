//! Observed native select inputs.
use ryo_table::table::schema::ColumnNumber;

/// Bucket-scanned reader paired with the logical column already filtered by the tree bucket index.
#[derive(Debug)]
pub struct BucketedReader<Reader> {
    /// Opened reader over the bucket-filtered temporary table.
    pub reader: Reader,
    /// Logical column whose positive literal constraints are already satisfied by every row.
    pub column: ColumnNumber,
}

/// Outcome of scanning a native syntax tree kind/field bucket for a select input.
#[derive(Debug)]
pub enum BucketedScan<Reader> {
    /// Non-empty bucket rows materialized into `slot`.
    Matched(BucketedReader<Reader>),
    /// Bucket scan succeeded with zero matching rows (no table allocated).
    Empty,
    /// Bucket scan declined; caller should read the input normally.
    Declined,
}
