//! Row cursors, lookup constraints and projection mappings used during selection.
use crate::compare::types::Scalar;
use crate::operator_catalog::collections::operators::select::types::Candidates;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellWord, Count, RowCount, RowNumber};
use ryo_table::table_read::interface::TableReadServicePort as TableRead;

/// Whether a two-source indexed equijoin drives from source 0 or source 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PairDirection {
    /// Source 0 drives source 1.
    Forward,
    /// Source 1 drives source 0.
    Reversed,
}

/// Whether a hit short-circuits the inner partner loop.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProbeMode {
    /// Emit all matching partner rows.
    Exhaustive,
    /// Stop scanning the partner for the current driving row after the first hit.
    StopOnFirst,
}

/// Lifecycle state of the cartesian odometer scanner.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ScanPhase {
    /// Before yielding the initial zero tuple.
    Initial,
    /// Advancing the odometer on subsequent steps.
    Advancing,
    /// All combinations have been yielded.
    Exhausted,
}

/// Stateful candidate row scanner shared by select execution and tests without requiring callbacks.
pub(crate) enum CandidateScan<'a, S: TableRead> {
    /// Indexed literal lookup on a single source.
    Literal {
        /// Matching row ordinals from the postings index.
        rows: &'a [RowNumber],
        /// Next unread position in `rows`.
        index: Count,
        /// One-element row tuple yielded by reference.
        current: [RowNumber; 1],
    },
    /// Linear literal scan over a tiny single source without building a postings index.
    LinearLiteral {
        /// Column cursor scanned linearly.
        column: S::Cursor<'a>,
        /// Required non-null literal key.
        key: CellWord,
        /// Next unread row ordinal.
        row: RowNumber,
        /// Total row count of the source.
        len: RowCount,
        /// One-element row tuple yielded by reference.
        current: [RowNumber; 1],
    },
    /// Merged postings from a multi-key literal membership lookup on a single source.
    OwnedLiteral {
        /// Sorted, deduplicated matching row ordinals.
        rows: Vec<RowNumber>,
        /// Next unread position in `rows`.
        index: Count,
        /// One-element row tuple yielded by reference.
        current: [RowNumber; 1],
    },
    /// Indexed equijoin over two sources.
    Pair {
        /// Driving table cursor for the join key column.
        driving_key: S::Cursor<'a>,
        /// Partner table queried by key postings.
        partner: &'a S,
        /// Key column on the partner side.
        partner_column: ColumnNumber,
        /// Driving side order.
        direction: PairDirection,
        /// Short-circuit policy for probed joins.
        probe_mode: ProbeMode,
        /// Next driving row ordinal to open.
        driver_row: RowNumber,
        /// Total number of driving rows.
        driver_len: RowCount,
        /// Active partner postings for the current driving row.
        partner_rows: &'a [RowNumber],
        /// Next unread position in `partner_rows`.
        partner_index: Count,
        /// Two-element row tuple yielded by reference.
        current: [RowNumber; 2],
    },
    /// Piece-routed equijoin over two sources using `partner.matching` into a reusable buffer.
    MatchingPair {
        /// Driving table cursor for the join key column.
        driving_key: S::Cursor<'a>,
        /// Partner table queried by piece-routable `matching`.
        partner: &'a S,
        /// Key column on the partner side.
        partner_column: ColumnNumber,
        /// Driving side order.
        direction: PairDirection,
        /// Short-circuit policy for probed joins.
        probe_mode: ProbeMode,
        /// Next driving row ordinal to open.
        driver_row: RowNumber,
        /// Total number of driving rows.
        driver_len: RowCount,
        /// Reusable buffer populated by `partner.matching` for the current driving row.
        partner_rows: Vec<RowNumber>,
        /// Next unread position in `partner_rows`.
        partner_index: Count,
        /// Two-element row tuple yielded by reference.
        current: [RowNumber; 2],
    },
    /// Linear nested-loop equijoin over a tiny partner without building a postings index.
    LinearPair {
        /// Driving table cursor for the join key column.
        driving_key: S::Cursor<'a>,
        /// Partner table cursor for the join key column.
        partner_key: S::Cursor<'a>,
        /// Total number of partner rows.
        partner_len: RowCount,
        /// Driving side order.
        direction: PairDirection,
        /// Short-circuit policy for probed joins.
        probe_mode: ProbeMode,
        /// Next driving row ordinal to open (`driver_row - 1` is active when `partner_row < partner_len`).
        driver_row: RowNumber,
        /// Total number of driving rows.
        driver_len: RowCount,
        /// Next partner row ordinal to inspect for the active driving row.
        partner_row: RowNumber,
        /// Non-null join key of the active driving row.
        active_key: CellWord,
        /// Two-element row tuple yielded by reference.
        current: [RowNumber; 2],
    },
    /// Cartesian odometer scan over arbitrary inputs.
    All {
        /// Input readers in source order.
        inputs: &'a [S],
        /// Iteration order with probed partner placed innermost.
        order: Vec<Count>,
        /// Short-circuit policy for probed joins.
        probe_mode: ProbeMode,
        /// Current row tuple yielded by reference.
        current: Vec<RowNumber>,
        /// Odometer lifecycle state.
        phase: ScanPhase,
    },
}

/// A direct column list joined to a closure origin with an optional destination equality.
pub(crate) struct SeedProjection<'selection> {
    /// Caller-side column supplying the closure root.
    pub(super) key: ColumnNumber,
    /// Optional driving column compared with the reached destination.
    pub(super) residual: Option<ColumnNumber>,
    /// Every term was verified to be a direct column when this projection was constructed.
    pub(super) terms: &'selection [Scalar],
}

/// Bitmask of source ordinals referenced by a scalar expression.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SourceMask(pub u64);

/// Whether a scalar expression contains a fallible pattern term whose lazy error order must hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fallibility {
    /// No fallible pattern terms occur in the expression.
    Pure,
    /// Expression contains at least one fallible pattern term.
    Fallible,
}

/// Relative selectivity priority of a cell domain for equality and join keys (`File` is lowest).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct KeyPriority(pub u8);

/// Whether a conjunct yielded a finite literal symbol constraint for a target column.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ColumnWordsMatch {
    /// Conjunct constrained the column to literal symbol words appended to the buffer.
    Matched,
    /// Conjunct did not constrain the column to finite literal symbols.
    Unmatched,
}

/// Single-source candidate paired with its cell-domain selectivity priority.
pub(crate) struct ScoredCandidate {
    /// Selectivity priority of the constrained column's domain.
    pub priority: KeyPriority,
    /// Indexable candidate scan.
    pub candidate: Candidates,
}
