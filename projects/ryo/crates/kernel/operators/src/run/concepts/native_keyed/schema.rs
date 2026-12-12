//! Data contracts for keyed native syntax tree probes and bucket scans.
use crate::kernels::concepts::select_plan::schema::ColumnMask;
use crate::operator_catalog::concepts::tokens::types::SourceOrdinal;
use crate::prepare::types::{BoundNode, RelationInput, TreeForm};
use crate::run::types::NativeExtent;
use ryo_table::{CellKind, CellWord, ColumnNumber, Count, Position, Tables};

/// An equality between one driver column and a projected native column.
#[derive(Clone, Copy)]
pub(super) struct JoinedColumn {
    /// Column read from each row of the driving table.
    pub driver: ColumnNumber,
    /// Ordinal in the original native relation.
    pub native: ColumnNumber,
    /// Shared cell kind of both columns.
    pub kind: CellKind,
}

/// Registered native keys use the original physical ordinals, even for a reordered consumer view.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Probe {
    /// Direct element ID or child ID.
    Element(ColumnNumber),
    /// All child rows for this parent ID.
    Parent(ColumnNumber),
    /// Exact source span, optionally constrained to the current file.
    Span {
        /// Encoded start and end in the driver.
        span: ColumnNumber,
        /// Driving file column when the predicate also contains file equality.
        file: Option<ColumnNumber>,
    },
}

/// Resolved native tree source backing either a direct `Tree` input or a single-hop `Base(Tree)`.
#[derive(Clone, Copy)]
pub(crate) struct ResolvedTreeSource<'p> {
    /// Underlying relation identifier for `native_extent`.
    pub relation: RelationInput,
    /// Native tree traversal form.
    pub form: TreeForm,
    /// Physical column ordinals in projection order (empty means implicit leading columns).
    pub columns: &'p [ColumnNumber],
}

/// Internal tree resolution paired with the upstream `Base` node's materialized row count, if any.
#[derive(Clone, Copy)]
pub(super) struct ResolvedWithBudget<'p> {
    /// Underlying tree projection metadata.
    pub source: ResolvedTreeSource<'p>,
    /// Row count of an upstream `Base` node when it is already materialized in the per-file frame.
    pub materialized_rows: Option<Count>,
}

/// Bucket-scanned reader paired with the logical column already filtered by the tree bucket index.
pub(crate) struct BucketedReader<'t, S: Tables + 't> {
    /// Opened reader over the bucket-filtered temporary table.
    pub reader: S::Reader<'t>,
    /// Logical column whose positive literal constraints are already satisfied by every row, if exact.
    pub column: Option<ColumnNumber>,
}

/// Outcome of probing a native syntax tree partner against driving join keys.
pub(crate) enum NativePartner<'t, S: Tables + 't> {
    /// Non-empty matching partner rows materialized into `slot`.
    Matched(S::Reader<'t>),
    /// Native probe succeeded with zero matching rows (no table allocated).
    Empty,
    /// Native probe declined; caller should read the partner input normally.
    Declined,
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

/// Matched native tree partner positions and metadata ready for validation and projection.
pub(super) struct MatchedPartner<'p> {
    /// Bound node owning the partner input.
    pub node: &'p BoundNode,
    /// Resolved tree source metadata.
    pub source: ResolvedTreeSource<'p>,
    /// Visible tree extent (`Own` or `Whole`).
    pub extent: NativeExtent,
    /// Open file word.
    pub file: CellWord,
    /// Partner source ordinal in `node`.
    pub partner: SourceOrdinal,
    /// Bitmask of logical partner columns read by the consumer.
    pub used_columns: ColumnMask,
    /// Sorted unique matching tree positions.
    pub matched: Vec<Position>,
}
