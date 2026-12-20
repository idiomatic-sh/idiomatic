//! Observed native select inputs.
use crate::prepare::types::TreeForm;
use crate::steps::types::RelationInput;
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

/// Outcome of probing a native syntax tree partner against driving join keys.
#[derive(Debug)]
pub enum NativePartner<Reader> {
    /// Non-empty matching partner rows materialized into `slot`.
    Matched(Reader),
    /// Native probe succeeded with zero matching rows (no table allocated).
    Empty,
    /// Native probe declined; caller should read the partner input normally.
    Declined,
}

/// Outcome of projecting one native syntax tree input directly for a set of distinct keys.
#[derive(Debug)]
pub enum KeyProbeResult<Table, Keys> {
    /// Non-empty matching rows materialized into an owned temporary table.
    Matched(Table),
    /// Native probe succeeded with zero matching rows (no table allocated).
    Empty,
    /// Native probe declined; caller retains `Keys` for the ordinary pull/gather path.
    Declined(Keys),
}

/// Resolved native tree source backing either a direct `Tree` input or a single-hop `Base(Tree)`.
#[derive(Clone, Copy)]
pub(crate) struct ResolvedTreeSource<'p, 'b, T> {
    /// Underlying relation identifier for `native_extent`.
    pub relation: RelationInput,
    /// Native tree traversal form.
    pub form: TreeForm,
    /// Physical column ordinals in projection order (empty means implicit leading columns).
    pub columns: &'p [ColumnNumber],
    /// Cached source table, if this input has already been materialized.
    pub cached: Option<&'b T>,
}

/// Native eligibility of a plan source in the current frame.
pub(crate) enum TreeSource<'p, 'b, T> {
    /// Direct native input or a transparent per-file base node.
    Resolved(ResolvedTreeSource<'p, 'b, T>),
    /// The ordinary operator path must provide this input.
    Deferred,
}
