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
use ryo_table::table::types::{CellWord, DirectSlice, KeyReach};
use ryo_table::table_read::interface::TableReadServicePort as TableRead;
/// Maximum contiguous partner row count scanned linearly in `Partner::Linear`.
const SMALL_PAIR_PARTNER_LIMIT: usize = 4;

/// Maximum `driver_rows * partner_rows` product scanned linearly in `Partner::Linear`.
const SMALL_PAIR_PRODUCT_LIMIT: usize = 64;

/// Logical request prior to checking the source list.
pub(crate) struct Request<'a, 'q, 'p, S> {
    /// Caller-selected table readers.
    pub(crate) inputs: &'a [S],
    /// Predicate from the query.
    pub(crate) candidates: &'q Candidates,
    /// Semijoin source, if one side may stop after the first hit.
    pub(crate) probe: &'p ProbeMark,
    /// Lookup scope in source order.
    pub(crate) reaches: [KeyReach; 2],
    /// Which translations may be scanned linearly.
    pub(crate) phase: PairPhase,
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
pub(super) enum Path<'a, 'q, S: TableRead> {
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

/// Only an arity-checked source choice can reach cursor construction.
pub(crate) struct BoundScan<'a, 'q, S: TableRead> {
    /// Bound readers for this predicate.
    pub(super) path: Path<'a, 'q, S>,
    /// Whether to advance the driver after a hit.
    pub(super) mode: ProbeMode,
}
impl<'a, 'q, S: TableRead> TryFrom<Request<'a, 'q, '_, S>> for BoundScan<'a, 'q, S> {
    type Error = OperatorFault;
    fn try_from(request: Request<'a, 'q, '_, S>) -> Result<Self, Self::Error> {
        let Request {
            inputs,
            candidates,
            probe,
            reaches,
            phase,
        } = request;
        let (mode, direction) = probe_order(inputs.len(), probe);
        let path = match candidates {
            Candidates::Literal { column, key } => {
                let [source] = inputs else {
                    return Err(OperatorFault::ShapeMismatch);
                };
                Path::Literal {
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
                Path::Membership(MembershipCandidates {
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
                        rows: Vec::new(),
                        index: 0_usize.into(),
                    }
                } else {
                    Partner::Indexed {
                        reader: other,
                        column,
                        remaining: &[],
                    }
                };

                Path::Pair {
                    source,
                    key,
                    partner,
                    driving,
                }
            }
            Candidates::All => Path::All(inputs, direction),
        };
        Ok(Self { path, mode })
    }
}

/// For a two-source semijoin, drive from the side whose rows are kept.
fn probe_order(arity: usize, probe: &ProbeMark) -> (ProbeMode, PairDirection) {
    if arity == 2
        && let ProbeMark::Probed(index) = probe
    {
        match usize::from(*index) {
            0 => (ProbeMode::StopOnFirst, PairDirection::Reversed),
            1 => (ProbeMode::StopOnFirst, PairDirection::Forward),
            _ => (ProbeMode::Exhaustive, PairDirection::Forward),
        }
    } else {
        (ProbeMode::Exhaustive, PairDirection::Forward)
    }
}
