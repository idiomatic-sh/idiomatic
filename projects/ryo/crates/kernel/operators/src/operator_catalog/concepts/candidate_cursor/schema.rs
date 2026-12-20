//! Validate source arity and checked row widths before opening a scan.
use super::types::{KeyRows, Partner};
use crate::compare::types::LiteralWord;
use crate::kernels::concepts::band::schema::PairPhase;
use crate::operands::types::ProbeMark;
use crate::operator_catalog::collections::operators::select::types::Candidates;
use crate::operator_catalog::concepts::select_execution::schema::{PairDirection, ProbeMode};
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::RowBuffer;
use ryo_table::table::types::RowNumber;
use ryo_table::table::types::{CellWord, DirectSlice, KeyReach};
use ryo_table::table_read::interface::TableReadServicePort as TableRead;

/// Maximum contiguous partner row count scanned linearly in `Partner::Linear`.
const SMALL_PAIR_PARTNER_LIMIT: usize = 4;

/// Maximum `driver_rows * partner_rows` product scanned linearly in `Partner::Linear`.
const SMALL_PAIR_PRODUCT_LIMIT: usize = 64;

/// Logical request prior to checking the source list.
#[derive(Debug, Clone, Copy)]
pub struct CandidatePlan<'q> {
    /// Predicate from the query.
    pub candidates: &'q Candidates,
    /// Semijoin source, if one side may stop after the first hit.
    pub probe: &'q ProbeMark,
    /// Lookup scope in source order.
    pub reaches: [KeyReach; 2],
    /// Which translations may be scanned linearly.
    pub phase: PairPhase,
}

/// Single column whose keys may be merged from multiple posting lists.
pub(super) struct MembershipCandidates<'a, 'q, S> {
    /// The one matching reader.
    pub(super) source: &'a S,
    /// Key field.
    pub(super) column: ColumnNumber,
    /// Distinct requested keys.
    pub(super) keys: &'q [LiteralWord],
    /// Index scope.
    pub(super) reach: KeyReach,
    /// Piece translation policy.
    pub(super) phase: PairPhase,
}

/// Physical source selection with the validated number of readers for each predicate.
pub(super) enum CandidateScanPath<'a, 'q, S: TableRead> {
    /// A Cartesian source has no rows, so no tuple is possible.
    Empty,
    /// An equality on exactly one reader.
    Literal {
        /// Reader for this predicate.
        source: &'a S,
        /// Field to test.
        column: ColumnNumber,
        /// Word to match.
        key: CellWord,
        /// Index scope.
        reach: KeyReach,
        /// Piece translation policy.
        phase: PairPhase,
    },
    /// A set of words on one reader.
    Membership(MembershipCandidates<'a, 'q, S>),
    /// Two inputs, with a representable driver and optional linear partner.
    Pair {
        /// Driver selected by size or probe direction.
        source: &'a S,
        /// Driver key column.
        key: ColumnNumber,
        /// Access path chosen for the opposite reader.
        partner: Partner<'a, S>,
        /// Permutation back to source order.
        driving: PairDirection,
    },
    /// Unrestricted Cartesian product.
    All(&'a [S], PairDirection),
}

/// One advance of the cursor, borrowing the tuple until its next advance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CandidateStep<'scan> {
    /// Source row ordinals in authored order.
    Tuple(&'scan [RowNumber]),
    /// This scan has no further candidates.
    Exhausted,
}

/// Only an arity-checked source choice can reach cursor construction.
pub(super) struct BoundScan<'a, 'q, S: TableRead> {
    /// Bound readers for this predicate.
    pub(super) path: CandidateScanPath<'a, 'q, S>,
    /// Whether to advance the driver after a hit.
    pub(super) mode: ProbeMode,
}
impl<'a, 'q, S: TableRead> TryFrom<(&'a [S], CandidatePlan<'q>)> for BoundScan<'a, 'q, S> {
    type Error = OperatorFault;
    fn try_from((inputs, request): (&'a [S], CandidatePlan<'q>)) -> Result<Self, Self::Error> {
        let reaches = request.reaches;
        let phase = request.phase;
        // Drive a semijoin from the side whose rows are kept.
        let (mode, direction) = match (inputs.len(), request.probe) {
            (2, ProbeMark::Probed(index)) if usize::from(*index) == 0 => {
                (ProbeMode::StopOnFirst, PairDirection::Reversed)
            }
            (2, ProbeMark::Probed(index)) if usize::from(*index) == 1 => {
                (ProbeMode::StopOnFirst, PairDirection::Forward)
            }
            _ => (ProbeMode::Exhaustive, PairDirection::Forward),
        };
        let path = match request.candidates {
            Candidates::Literal { column, key } => {
                let [source] = inputs else {
                    return Err(OperatorFault::ShapeMismatch);
                };
                CandidateScanPath::Literal {
                    source,
                    column: *column,
                    key: *key,
                    reach: reaches[0],
                    phase,
                }
            }
            Candidates::Member { column, keys } => {
                let [source] = inputs else {
                    return Err(OperatorFault::ShapeMismatch);
                };
                CandidateScanPath::Membership(MembershipCandidates {
                    source,
                    column: *column,
                    keys,
                    reach: reaches[0],
                    phase,
                })
            }
            Candidates::Pair { left, right } => {
                let [lhs, rhs] = inputs else {
                    return Err(OperatorFault::ShapeMismatch);
                };
                let driving = if mode == ProbeMode::StopOnFirst {
                    direction
                } else if usize::from(rhs.rows()) < usize::from(lhs.rows()) {
                    PairDirection::Reversed
                } else {
                    PairDirection::Forward
                };
                let (source, other, key, column, reach) = match driving {
                    PairDirection::Reversed => (rhs, lhs, *right, *left, reaches[0]),
                    PairDirection::Forward => (lhs, rhs, *left, *right, reaches[1]),
                };
                let driver_count = usize::from(source.rows());
                let partner_count = usize::from(other.rows());
                let _checked = u32::try_from(driver_count)
                    .map_err(|_overflow| OperatorFault::ShapeMismatch)?;
                let tiny = (partner_count <= SMALL_PAIR_PARTNER_LIMIT
                    || driver_count.saturating_mul(partner_count) <= SMALL_PAIR_PRODUCT_LIMIT)
                    .then(|| other.column(column))
                    .filter(|cursor| {
                        phase == PairPhase::CrossFile
                            || matches!(cursor.direct_slice(), DirectSlice::Contiguous(_))
                    });
                let partner = if let Some(cursor) = tiny {
                    let end = u32::try_from(partner_count)
                        .map_err(|_overflow| OperatorFault::ShapeMismatch)?;
                    Partner::Linear {
                        rows: KeyRows {
                            column: cursor,
                            row: end.into(),
                            len: other.rows(),
                        },
                        key: u64::MAX.into(),
                    }
                } else if reach == KeyReach::FilePieces {
                    Partner::Pieces {
                        reader: other,
                        column,
                        rows: RowBuffer::default(),
                        index: 0_usize.into(),
                    }
                } else {
                    Partner::Indexed {
                        reader: other,
                        column,
                        remaining: &[],
                    }
                };

                CandidateScanPath::Pair {
                    source,
                    key,
                    partner,
                    driving,
                }
            }
            Candidates::All => CandidateScanPath::try_from((inputs, direction))?,
        };
        Ok(Self { path, mode })
    }
}

/// Bind an unrestricted product. No sources yield one empty tuple. An empty
/// source yields none, even if another input is wider than the row ordinal.
impl<'a, S: TableRead> TryFrom<(&'a [S], PairDirection)> for CandidateScanPath<'a, '_, S> {
    type Error = OperatorFault;
    fn try_from((inputs, direction): (&'a [S], PairDirection)) -> Result<Self, Self::Error> {
        let mut largest = 0;
        for source in inputs {
            let Some(last) = usize::from(source.rows()).checked_sub(1) else {
                return Ok(Self::Empty);
            };
            largest = largest.max(last);
        }
        // The odometer only needs to represent the last row, never one past it.
        let _checked = u32::try_from(largest).map_err(|_overflow| OperatorFault::ShapeMismatch)?;
        Ok(Self::All(inputs, direction))
    }
}
