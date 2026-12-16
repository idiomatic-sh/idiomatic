//! Internal data types and execution context for the antijoin operator.
use crate::kernels::concepts::band::schema::PairPhase;
use crate::operands::types::FileDomain;
use rustc_hash::FxHasher;
use ryo_table::column_read::interface::ColumnReadServicePort as ColumnRead;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, KeyReach, RowNumber};
use std::hash::Hasher as _;

/// Precomputed composite Fx hash over all antijoin key columns.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct KeyHash(pub u64);

/// Distinct left-hand key group ordinal assigned in encounter order.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct KeyGroup(pub u32);

/// A row's projected key. Cells remain in the source even when keys collide.
#[derive(Clone, Copy)]
pub(super) struct AntijoinKey<'a, C>(pub &'a [C], pub RowNumber);

impl<C: ColumnRead> From<AntijoinKey<'_, C>> for KeyHash {
    #[inline]
    fn from(AntijoinKey(cols, row): AntijoinKey<'_, C>) -> Self {
        let mut hasher = FxHasher::default();
        match cols {
            [first, second] => {
                hasher.write_u64(u64::from(first.at(row)));
                hasher.write_u64(u64::from(second.at(row)));
            }
            [first, second, third] => {
                hasher.write_u64(u64::from(first.at(row)));
                hasher.write_u64(u64::from(second.at(row)));
                hasher.write_u64(u64::from(third.at(row)));
            }
            other => {
                for col in other {
                    hasher.write_u64(u64::from(col.at(row)));
                }
            }
        }
        Self(hasher.finish())
    }
}

/// One representative right-hand row stored in a composite-key antijoin hash table.
#[derive(Clone, Copy)]
pub(super) struct RightKeyEntry {
    /// Precomputed composite hash over all right key columns.
    pub hash: KeyHash,
    /// Representative right-hand row supplying the composite key cells.
    pub row: RowNumber,
}

/// One distinct left-hand key group stored when indexing the smaller left side.
#[derive(Clone, Copy)]
pub(super) struct LeftKeyEntry {
    /// Precomputed composite hash over all left key columns.
    pub hash: KeyHash,
    /// Representative left-hand row supplying the composite key cells.
    pub row: RowNumber,
    /// Distinct group ordinal assigned to all left rows sharing this key.
    pub group: KeyGroup,
}

/// Whether a distinct left-hand key group has been matched by at least one right-hand row.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum KeyMatch {
    /// No right-hand row has matched this key group yet.
    Unmatched,
    /// At least one right-hand row has matched this key group.
    Matched,
}

/// Classification of one `(left, right)` key column pair for elision and selectivity ordering.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PairKind {
    /// Both key columns have `CellKind::File` (safe to elide under `SingleFileClean`).
    FilePair,
    /// Both key columns share the same non-`File` `CellKind`.
    Same(CellKind),
    /// Left and right key columns have distinct `CellKind`s (must never be elided as `File`).
    Mismatched,
}

/// Execution phase and per-key `KeyReach` metadata for antijoin strategy selection.
#[derive(Clone, Copy)]
pub(crate) struct AntijoinContext<'a> {
    /// Single-file vs general file-domain elision guarantee.
    pub file_domain: FileDomain,
    /// Single-file vs cross-file execution phase.
    pub phase: PairPhase,
    /// Per-key-column `KeyReach` aligned with `arguments.right_on` (empty defaults to `EveryPiece`).
    pub right_reaches: &'a [KeyReach],
}

/// A file-local operation has no cross-file piece routing information.
impl From<FileDomain> for AntijoinContext<'_> {
    fn from(file_domain: FileDomain) -> Self {
        Self {
            file_domain,
            phase: match file_domain {
                FileDomain::SingleFileClean => PairPhase::SingleFileClean,
                FileDomain::General => PairPhase::SingleFile,
            },
            right_reaches: &[],
        }
    }
}

/// One aligned `(left, right)` antijoin key column pair with its kind and right-hand reach.
#[derive(Clone, Copy)]
pub(super) struct KeyPair {
    /// Left key column ordinal.
    pub left: ColumnNumber,
    /// Right key column ordinal.
    pub right: ColumnNumber,
    /// Kind classification of the aligned column pair.
    pub kind: PairKind,
    /// Piece-routing reach of `right` on this column.
    pub reach: KeyReach,
}

/// Selectivity tier for choosing the primary `right.find` probe column (lower is more selective).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum SelectivityRank {
    /// Highest-selectivity node identifier.
    Node,
    /// Cross-file `CellKind::File` key enabling `KeyReach` piece-pruning.
    CrossFile,
    /// High-selectivity span identifier.
    Span,
    /// Medium-cardinality symbol or numeric values.
    Medium,
    /// Mismatched left/right cell kinds.
    Mismatched,
    /// Low-cardinality boolean flags or single-file identifiers.
    Low,
}

/// Execution phase and primary-column metadata passed into single- and multi-key probe helpers.
#[derive(Clone, Copy)]
pub(crate) struct ProbePolicy {
    /// Primary column kind classification (for multi-key low-cardinality detection).
    pub(super) kind: PairKind,
    /// Piece-routing reach of `right` on the primary probe column.
    pub(super) reach: KeyReach,
    /// Single-file vs cross-file execution phase.
    pub(super) phase: PairPhase,
}

/// Whether an asymmetric cross-file `EveryPiece` antijoin should index `left` and scan `right`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ScanDecision {
    /// Index the smaller `left` side and stream-scan `right` sequentially.
    BuildLeftScanRight,
    /// Probe `right` via postings (`find`) or composite fallback.
    ProbeRight,
}

/// Shapes aligned with the left and right readers of one bound antijoin.
#[derive(Clone, Copy)]
pub(crate) struct AntijoinShapes<'a> {
    /// Shape of the left input.
    pub left: &'a Shape,
    /// Shape of the right input.
    pub right: &'a Shape,
}

/// Compare composite keys in the planned probe order without copying their cells.
pub(crate) struct CompositeProbeReader<'a, L, R>(
    /// Key columns for the left row.
    pub(super) &'a [L],
    /// Corresponding key columns for the right row.
    pub(super) &'a [R],
);

impl<'a, L, R> From<(&'a [L], &'a [R])> for CompositeProbeReader<'a, L, R> {
    fn from((left, right): (&'a [L], &'a [R])) -> Self {
        Self(left, right)
    }
}
