//! Data contracts for two-source filter pushdown and sorted-band joins.
use crate::compare::types::{Comparator, Scalar};
use ryo_table::{CellKind, ColumnNumber};

/// Which input of a two-source select plays a given role (`Left` = 0, `Right` = 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BandSide {
    /// First source (`SourceOrdinal(0)`).
    Left,
    /// Second source (`SourceOrdinal(1)`).
    Right,
}

/// Whether a specialized pair/band path executed the select or fell back to standard select.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BandHandled {
    /// Specialized path executed the two-source select completely.
    Handled,
    /// Not eligible; caller should run the standard select path.
    Fallback,
}

/// Ordering domain of a sorted-band inequality column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BandDomain {
    /// Signed 64-bit whole numbers (`CellKind::Number`).
    Signed,
    /// Unsigned 64-bit identifiers or spans (`CellKind::Node` / `CellKind::Span`).
    Unsigned,
}

/// One equality constraint between a probed column and a kept-side expression of matching kind.
pub(crate) struct BandEq<'a> {
    /// Column read from each probed row.
    pub probed_col: ColumnNumber,
    /// Expression evaluated against each kept row.
    pub kept_expr: &'a Scalar,
    /// Original equality predicate for hash-collision recheck when multiple equality keys exist.
    pub original: &'a Scalar,
}

/// One inequality bound normalized as `probed_col <op> kept_expr`.
pub(crate) struct BandBound<'a> {
    /// Normalized comparator with the probed column on the left.
    pub op: Comparator,
    /// Bound expression evaluated against each kept row.
    pub kept_expr: &'a Scalar,
    /// Original comparison predicate used if the kept expression evaluates to a different cell kind.
    pub original: &'a Scalar,
}

/// Decomposition of a two-source select predicate for sorted-band execution.
pub(crate) struct BandShape<'a> {
    /// Driving (kept) side of the join.
    pub kept_side: BandSide,
    /// Sorted (probed) side of the join.
    pub probed_side: BandSide,
    /// Constant conjuncts referencing neither source.
    pub constants: Vec<&'a Scalar>,
    /// Single-source conjuncts referencing only `kept_side`.
    pub kept_filters: Vec<&'a Scalar>,
    /// Single-source conjuncts referencing only `probed_side`.
    pub probed_filters: Vec<&'a Scalar>,
    /// Cross-source equalities partitioning probed rows into sorted runs.
    pub eqs: Vec<BandEq<'a>>,
    /// Inequality band column on `probed_side`.
    pub band_col: ColumnNumber,
    /// Cell domain of `band_col`.
    pub band_kind: CellKind,
    /// Signed or unsigned ordering of `band_col`.
    pub band_domain: BandDomain,
    /// Inequality bounds on `band_col`.
    pub bounds: Vec<BandBound<'a>>,
    /// Remaining cross-source conjuncts evaluated on candidate pairs inside the band.
    pub rest: Vec<&'a Scalar>,
}

/// Whether a two-source select executes within a single file or across multiple files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PairPhase {
    /// Per-file execution where every `CellKind::File` cell is guaranteed to equal the open file.
    SingleFileClean,
    /// Per-file execution where inputs may carry synthetic or project-scoped file values.
    SingleFile,
    /// Cross-file execution where rows may originate from different files.
    CrossFile,
}

/// Whether a select input table is consumed solely by this step or shared across consumers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SourceSharing {
    /// Temporary (native keyed, bucketed, restricted) or unprotected single-consumer node table.
    SingleUse,
    /// Shared multi-consumer node or base relation whose built `ColumnIndex` can amortize.
    Shared,
}

/// Execution context passed into two-source band and pushdown join executors.
#[derive(Clone, Copy)]
pub(crate) struct PairContext<'a, C> {
    /// Pre-opened column cursors for both input sources (`columns[0]`, `columns[1]`).
    pub columns: &'a [&'a [C]],
    /// Logical column already bucket-filtered by `select_bucket` for each source, if any.
    pub bucketed: [Option<ColumnNumber>; 2],
    /// Single-file vs cross-file execution phase.
    pub phase: PairPhase,
    /// Piece-routing reach for each side's primary join key column (`EveryPiece` when non-population).
    pub reaches: [ryo_table::KeyReach; 2],
    /// Whether each input source is single-use or potentially shared across consumers.
    pub sharing: [SourceSharing; 2],
}

/// Decomposition of a two-source select predicate for single-source pushdown and equijoin execution.
pub(crate) struct SplitPair<'a> {
    /// Constant conjuncts referencing neither source.
    pub constants: Vec<&'a Scalar>,
    /// Single-source conjuncts referencing only source 0.
    pub left: Vec<&'a Scalar>,
    /// Single-source conjuncts referencing only source 1.
    pub right: Vec<&'a Scalar>,
    /// Cross-source conjuncts referencing both sources.
    pub cross: Vec<&'a Scalar>,
}
