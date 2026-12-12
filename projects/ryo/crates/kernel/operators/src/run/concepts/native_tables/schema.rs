//! Data contracts for native syntax tree projections and bucket scans.
use crate::kernels::concepts::select_plan::schema::ColumnMask;
use crate::prepare::types::TreeForm;
use crate::run::types::NativeExtent;
use ryo_table::{CellWord, ColumnNumber, Count, Shape};

/// A place in the original input, measured in physical lines and bytes.
pub(super) struct SourcePlace {
    /// Line number beginning at one.
    pub line: Count,
    /// Byte displacement from the line's start, beginning at zero.
    pub column: Count,
}

/// The prepared physical columns of one native relation.
#[derive(Clone, Copy)]
pub(crate) struct Projection<'a> {
    /// Stable place of the projection in the prepared plan.
    pub writer: crate::run::types::WriterSlot,
    /// Declared output names, kinds, and their order.
    pub shape: &'a Shape,
    /// Native relation providing the values.
    pub form: TreeForm,
    /// Explicit source ordinals, or implicit leading columns when empty.
    pub columns: &'a [ColumnNumber],
}

/// Native coverage of a projected table: push onto `buffers.temporaries` or return caller-owned.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum TableRetention {
    /// Push onto `buffers.temporaries` for automatic release at step exit.
    Temporary,
    /// Return caller-owned (caller is responsible for calling `store.release`).
    Owned,
}

/// Options controlling file word, column-usage elision, and table retention for `project_with`.
#[derive(Clone, Copy)]
pub(crate) struct ProjectOptions {
    /// Open file word written into file columns.
    pub file: CellWord,
    /// Bitmask of logical columns read by the consumer (`ALL_COLUMNS_MASK` means all).
    pub used_columns: ColumnMask,
    /// Whether the materialized table is tracked in `buffers.temporaries` or caller-owned.
    pub retention: TableRetention,
}

/// Parameters for a kind/field bucket scan over a native syntax tree relation.
#[derive(Clone, Copy)]
pub(crate) struct BucketScan<'a> {
    /// Physical projection descriptor.
    pub projection: Projection<'a>,
    /// Visible tree extent (`Own` or `Whole`).
    pub extent: NativeExtent,
    /// Open file word written into file columns.
    pub file: CellWord,
    /// Source ordinal within the select predicate.
    pub source_ordinal: crate::operator_catalog::concepts::tokens::types::SourceOrdinal,
    /// Bound select condition to inspect for kind/field literal constraints.
    pub condition: &'a crate::compare::types::Scalar,
    /// Optional upper bound on total bucket rows when an upstream `Base` is already materialized.
    pub max_bucket_rows: Option<Count>,
    /// Bitmask of logical columns referenced by the consuming select (`ALL_COLUMNS_MASK` means all).
    pub used_columns: ColumnMask,
}

/// One pure grammar-kind predicate (`Test`, `NotEqual`, or negative `MemberSet`) on `kind`.
pub(super) enum KindPredicate<'a> {
    /// Pre-bound text predicate (`matches`, `starts_with`, `ends_with`, `glob_any`, ...).
    Test(
        &'a crate::compare::types::BoundComparison,
        crate::compare::types::AnswerScope,
    ),
    /// Inequality against a constant symbol word (`kind != lit`).
    NotEqual(CellWord),
    /// Negative membership (`kind not in [...]` or folded `kind != a and kind != b`).
    MemberSet(
        &'a crate::compare::types::SymbolSet,
        crate::compare::types::Membership,
    ),
}

/// Bucket-materialized table paired with the logical column already filtered by the tree bucket index.
pub(crate) struct BucketedTable<T> {
    /// Temporary table holding only the matching bucket rows.
    pub table: T,
    /// Logical column whose positive literal constraints are already satisfied, if exact.
    pub column: Option<ColumnNumber>,
}

/// Outcome of scanning a native syntax tree kind/field bucket.
pub(crate) enum BucketMaterialize<T> {
    /// At least one matching tree position was materialized into a bucketed table.
    Matched(BucketedTable<T>),
    /// Bucket scan succeeded with zero matching positions (no table allocated).
    Empty,
    /// Predicate or budget was ineligible for bucket scanning; fall back to standard input.
    Declined,
}
