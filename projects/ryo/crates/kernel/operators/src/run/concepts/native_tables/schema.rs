//! Physical column projection over a native input.
use crate::compare::types::{LiteralWord, Scalar};
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::types::TreeForm;
use crate::run::types::{ColumnMask, NativeExtent, WriterSlot};
use crate::steps::types::SourceOrdinal;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellWord, Count, Position};

/// The prepared physical columns of one native relation.
#[derive(Clone, Copy, Debug)]
pub struct NativeProjection<'a> {
    /// Stable place of the projection in the prepared plan.
    pub writer: WriterSlot,
    /// Declared output names, kinds, and their order.
    pub shape: &'a Shape,
    /// Native relation providing the values.
    pub form: TreeForm,
    /// Explicit source ordinals, or implicit leading columns when empty.
    pub columns: &'a [ColumnNumber],
    /// Bitmask of logical output columns read by the consumer (`ColumnMask::ALL` for shared tables).
    pub used_columns: ColumnMask,
}

/// Maximum cost permitted for an indexed read.
#[derive(Debug, Clone, Copy)]
pub enum BucketBudget {
    /// No previously computed table exists.
    Unbounded,
    /// Fall back to the cached table at this many rows.
    Below(Count),
}

/// Parameters for a kind/field bucket scan over a native syntax tree relation.
#[derive(Clone, Copy, Debug)]
pub struct BucketScan<'a> {
    /// Physical projection descriptor.
    pub projection: NativeProjection<'a>,
    /// Visible tree extent (`Own` or `Whole`).
    pub extent: NativeExtent,
    /// Open file word written into file columns.
    pub file: CellWord,
    /// Source ordinal within the select predicate.
    pub source_ordinal: SourceOrdinal,
    /// Bound select condition to inspect for kind/field literal constraints.
    pub condition: &'a Scalar,
    /// Precomputed sorted positive literal words for the target bucket column (implies non-fallible).
    pub precomputed_required: Option<&'a [LiteralWord]>,
    /// Row budget derived from the upstream cached table, if present.
    pub max_bucket_rows: BucketBudget,
}

/// Bucket-materialized table paired with the logical column already filtered by the tree bucket index.
#[derive(Debug)]
pub struct BucketedTable<T> {
    /// Temporary table holding only the matching bucket rows.
    pub table: T,
    /// Logical column whose positive literal constraints are already satisfied.
    pub column: ColumnNumber,
}

/// Outcome of scanning a native syntax tree kind/field bucket.
#[derive(Debug)]
pub enum BucketMaterialize<T> {
    /// At least one matching tree position was materialized into a bucketed table.
    Matched(BucketedTable<T>),
    /// Bucket scan succeeded with zero matching positions (no table allocated).
    Empty,
    /// Predicate or budget was ineligible for bucket scanning; fall back to standard input.
    Declined,
}

/// Validated tree positions selected for column-major native materialization.
#[derive(Clone, Copy, Debug)]
pub(super) enum RowSelection<'p> {
    /// Contiguous tree positions `0..len`.
    Contiguous(usize),
    /// Explicit slice of validated tree positions.
    Positions(&'p [Position]),
}

impl RowSelection<'_> {
    /// Number of rows represented by this selection.
    pub(super) const fn len(self) -> usize {
        match self {
            Self::Contiguous(len) => len,
            Self::Positions(positions) => positions.len(),
        }
    }
}

/// Number of writable columns after checking physical ordinals and output width.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct NativeWidth(pub usize);

impl TryFrom<NativeProjection<'_>> for NativeWidth {
    type Error = OperatorFault;
    fn try_from(projection: NativeProjection<'_>) -> Result<Self, Self::Error> {
        let width = projection.shape.as_ref().len();
        let physical_width = match projection.form {
            TreeForm::Elements | TreeForm::Edges => 5_u32,
            TreeForm::Places => 9_u32,
            TreeForm::TokenLinks => return Err(OperatorFault::WrongOperation),
        };
        let valid = if projection.columns.is_empty() {
            u32::try_from(width).is_ok_and(|requested| requested <= physical_width)
        } else {
            projection.columns.len() == width
                && projection
                    .columns
                    .iter()
                    .all(|ordinal| u32::from(*ordinal) < physical_width)
        };
        if !valid {
            return Err(OperatorFault::ShapeMismatch);
        }
        Ok(Self(width))
    }
}
