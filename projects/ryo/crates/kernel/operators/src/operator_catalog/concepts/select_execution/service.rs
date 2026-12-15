// ignore: idiomatic.arch/file-length - select_execution::service holds candidate planning, postings/pair/cartesian scanners, and projection shape binding as one cohesive select-planning module
//! Plan and scan candidate rows and recognize closure-seeded selects.
use super::interface::SelectExecutionServicePort;
use super::schema::{
    ColumnPredicate, ColumnWordsMatch, Conjuncts, Fallibility, KeyPriority, PairDirection,
    ProbeMode, ProjectionKey, ScanPhase, ScoredCandidate, SeedJoin, SeedProjection, SourceMask,
    SourcePredicate,
};
use crate::compare::types::{
    BoundComparison, Comparator, Function, LiteralWord, Membership, Scalar,
};
use crate::kernels::concepts::band::schema::PairPhase;
use crate::operands::types::{CountMark, ProbeMark};
use crate::operator_catalog::collections::operators::select::types::{
    Candidates, ProjectedColumn, Selection,
};
use crate::operator_catalog::concepts::candidate_cursor::interface::CandidateCursorServicePort;
use crate::operator_catalog::concepts::candidate_inputs::interface::CandidateInputsServicePort;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::steps::types::SourceOrdinal;
use instrumentation::Instruments as _;
use ryo_table::column_read::interface::ColumnReadServicePort;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{
    CellKind, CellWord, Count, DirectSlice, KeyReach, RowCount, RowHit, RowNumber,
};
use ryo_table::table_read::interface::TableReadServicePort as TableRead;
use ryo_tree::tree_read::types::Presence;
use std::sync::Arc;

/// Maximum contiguous single-source row count scanned linearly before `rows_of`.
const SMALL_SINGLE_SCAN_LIMIT: usize = 16;

/// Maximum contiguous partner row count scanned linearly in `CandidateCursorService::LinearPair`.
const SMALL_PAIR_PARTNER_LIMIT: usize = 4;

/// Maximum `driver_rows * partner_rows` product scanned linearly in `CandidateCursorService::LinearPair`.
const SMALL_PAIR_PRODUCT_LIMIT: usize = 64;

/// Open a single-source multi-key postings scan, scanning linearly on tiny tables, routing through
/// `find` for `FilePieces` columns, or borrowing directly via `rows_of`.
fn open_member<'a, S>(
    source: &'a S,
    column: ColumnNumber,
    keys: &[LiteralWord],
    reach: KeyReach,
    phase: PairPhase,
) -> CandidateCursorService<'a, S>
where
    S: TableRead,
{
    let total = usize::from(source.rows());
    if total <= SMALL_SINGLE_SCAN_LIMIT {
        let cursor = source.column(column);
        match cursor.direct_slice() {
            DirectSlice::Contiguous(slice) => {
                let mut matched = Vec::new();
                for (idx, &cell) in slice.iter().take(total).enumerate() {
                    let word = u64::from(cell);
                    if word != u64::MAX
                        && keys.contains(&LiteralWord(word))
                        && let Ok(row_u32) = u32::try_from(idx)
                    {
                        matched.push(RowNumber::from(row_u32));
                    }
                }
                return CandidateCursorService::OwnedLiteral {
                    rows: matched,
                    index: Count::from(0),
                    current: [RowNumber::from(0)],
                };
            }
            DirectSlice::Translated if phase == PairPhase::CrossFile => {
                let mut matched = Vec::new();
                for idx in 0..total {
                    if let Ok(row_u32) = u32::try_from(idx) {
                        let row = RowNumber::from(row_u32);
                        let word = u64::from(cursor.at(row));
                        if word != u64::MAX && keys.contains(&LiteralWord(word)) {
                            matched.push(row);
                        }
                    }
                }
                return CandidateCursorService::OwnedLiteral {
                    rows: matched,
                    index: Count::from(0),
                    current: [RowNumber::from(0)],
                };
            }
            DirectSlice::Translated => {}
        }
    }
    if reach == KeyReach::FilePieces {
        let mut rows = Vec::new();
        for &key in keys {
            rows.extend(source.find(column, key.0.into()));
        }
        rows.sort_unstable();
        rows.dedup();
        return CandidateCursorService::OwnedLiteral {
            rows,
            index: Count::from(0),
            current: [RowNumber::from(0)],
        };
    }
    let mut single: Option<&'a [RowNumber]> = None;
    let mut merged: Option<Vec<RowNumber>> = None;
    for &key in keys {
        let slice = source.rows_of(column, key.0.into()).0;
        if slice.is_empty() {
            continue;
        }
        if let Some(buf) = &mut merged {
            buf.extend_from_slice(slice);
        } else if let Some(first) = single {
            let mut buf = Vec::with_capacity(first.len() + slice.len());
            buf.extend_from_slice(first);
            buf.extend_from_slice(slice);
            merged = Some(buf);
        } else {
            single = Some(slice);
        }
    }
    if let Some(mut rows) = merged {
        rows.sort_unstable();
        rows.dedup();
        CandidateCursorService::OwnedLiteral {
            rows,
            index: Count::from(0),
            current: [RowNumber::from(0)],
        }
    } else {
        CandidateCursorService::Literal {
            rows: single.unwrap_or(&[]),
            index: Count::from(0),
            current: [RowNumber::from(0)],
        }
    }
}

/// Open a two-source equijoin candidate scan, bypassing postings on tiny partners and routing
/// `FilePieces` partners through `matching` to avoid population materialization.
fn open_pair_candidates<'a, S>(
    lhs: &'a S,
    rhs: &'a S,
    columns: [ColumnNumber; 2],
    probe_mode: ProbeMode,
    probe_direction: PairDirection,
    reaches: [KeyReach; 2],
    phase: PairPhase,
) -> Result<CandidateCursorService<'a, S>, OperatorFault>
where
    S: TableRead,
{
    let [left, right] = columns;
    let direction = if probe_mode == ProbeMode::StopOnFirst {
        probe_direction
    } else if usize::from(rhs.rows()) < usize::from(lhs.rows()) {
        PairDirection::Reversed
    } else {
        PairDirection::Forward
    };
    let (driver, partner, driving_column, partner_column, partner_reach) = match direction {
        PairDirection::Reversed => (rhs, lhs, right, left, reaches[0]),
        PairDirection::Forward => (lhs, rhs, left, right, reaches[1]),
    };
    let driver_count = usize::from(driver.rows());
    let partner_count = usize::from(partner.rows());
    let _checked = u32::try_from(driver_count).map_err(|_overflow| OperatorFault::ShapeMismatch)?;
    if partner_count <= SMALL_PAIR_PARTNER_LIMIT
        || driver_count.saturating_mul(partner_count) <= SMALL_PAIR_PRODUCT_LIMIT
    {
        let partner_key = partner.column(partner_column);
        if phase == PairPhase::CrossFile
            || matches!(partner_key.direct_slice(), DirectSlice::Contiguous(_))
        {
            let partner_end =
                u32::try_from(partner_count).map_err(|_overflow| OperatorFault::ShapeMismatch)?;
            return Ok(CandidateCursorService::LinearPair {
                driving_key: driver.column(driving_column),
                partner_key,
                partner_len: partner.rows(),
                direction,
                probe_mode,
                driver_row: RowNumber::from(0),
                driver_len: driver.rows(),
                partner_row: RowNumber::from(partner_end),
                active_key: CellWord::from(u64::MAX),
                current: [RowNumber::from(0); 2],
            });
        }
    }
    if partner_reach == KeyReach::FilePieces {
        return Ok(CandidateCursorService::MatchingPair {
            driving_key: driver.column(driving_column),
            partner,
            partner_column,
            direction,
            probe_mode,
            driver_row: RowNumber::from(0),
            driver_len: driver.rows(),
            partner_rows: Vec::new(),
            partner_index: Count::from(0),
            current: [RowNumber::from(0); 2],
        });
    }
    Ok(CandidateCursorService::Pair {
        driving_key: driver.column(driving_column),
        partner,
        partner_column,
        direction,
        probe_mode,
        driver_row: RowNumber::from(0),
        driver_len: driver.rows(),
        partner_rows: &[],
        partner_index: Count::from(0),
        current: [RowNumber::from(0); 2],
    })
}

/// Find the next matching row in a linear literal column scan.
fn next_linear_literal<C>(
    column: &C,
    key: CellWord,
    row: &mut RowNumber,
    len: RowCount,
) -> Option<RowNumber>
where
    C: ColumnReadServicePort,
{
    let limit = usize::from(len);
    let mut idx = usize::try_from(u32::from(*row)).unwrap_or(usize::MAX);
    if let DirectSlice::Contiguous(slice) = column.direct_slice() {
        let bound = limit.min(slice.len());
        while idx < bound {
            let found_idx = idx;
            let matched = slice.get(idx).copied() == Some(key);
            idx += 1;
            if matched {
                *row = RowNumber::from(u32::try_from(idx).unwrap_or(u32::MAX));
                return Some(RowNumber::from(
                    u32::try_from(found_idx).unwrap_or(u32::MAX),
                ));
            }
        }
        *row = RowNumber::from(u32::try_from(idx).unwrap_or(u32::MAX));
        return None;
    }
    while idx < limit {
        let at = RowNumber::from(u32::try_from(idx).unwrap_or(u32::MAX));
        idx += 1;
        if column.at(at) == key {
            *row = RowNumber::from(u32::try_from(idx).unwrap_or(u32::MAX));
            return Some(at);
        }
    }
    *row = RowNumber::from(u32::try_from(idx).unwrap_or(u32::MAX));
    None
}

/// Find the next non-null driving key in a linear pair scan.
fn next_linear_driver<C>(
    driving_key: &C,
    driver_row: &mut RowNumber,
    driver_len: RowCount,
) -> Option<CellWord>
where
    C: ColumnReadServicePort,
{
    let limit = usize::from(driver_len);
    let mut idx = usize::try_from(u32::from(*driver_row)).unwrap_or(usize::MAX);
    if let DirectSlice::Contiguous(slice) = driving_key.direct_slice() {
        let bound = limit.min(slice.len());
        while idx < bound {
            let key = slice.get(idx).copied().unwrap_or_else(|| u64::MAX.into());
            idx += 1;
            if u64::from(key) != u64::MAX {
                *driver_row = RowNumber::from(u32::try_from(idx).unwrap_or(u32::MAX));
                return Some(key);
            }
        }
        *driver_row = RowNumber::from(u32::try_from(idx).unwrap_or(u32::MAX));
        return None;
    }
    while idx < limit {
        let at = RowNumber::from(u32::try_from(idx).unwrap_or(u32::MAX));
        idx += 1;
        let key = driving_key.at(at);
        if u64::from(key) != u64::MAX {
            *driver_row = RowNumber::from(u32::try_from(idx).unwrap_or(u32::MAX));
            return Some(key);
        }
    }
    *driver_row = RowNumber::from(u32::try_from(idx).unwrap_or(u32::MAX));
    None
}

/// Stateful candidate row scanner shared by select execution and tests without requiring callbacks.
enum CandidateCursorService<'a, S: TableRead> {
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

/// Advance the driving row cursor of a `CandidateCursorService::Pair` to the next non-empty partner bucket.
#[inline]
fn next_pair_bucket<'a, S>(
    driving_key: &S::Cursor<'a>,
    partner: &'a S,
    partner_column: ColumnNumber,
    driver_row: &mut RowNumber,
    driver_len: RowCount,
) -> Option<&'a [RowNumber]>
where
    S: TableRead,
{
    let limit = usize::from(driver_len);
    if let DirectSlice::Contiguous(slice) = driving_key.direct_slice() {
        let mut idx = usize::try_from(u32::from(*driver_row)).unwrap_or(usize::MAX);
        while idx < limit {
            let key = slice.get(idx).copied().unwrap_or_else(|| u64::MAX.into());
            idx += 1;
            if u64::from(key) == u64::MAX {
                continue;
            }
            let rows = partner.rows_of(partner_column, key).0;
            if !rows.is_empty() {
                *driver_row = RowNumber::from(u32::try_from(idx).unwrap_or(u32::MAX));
                return Some(rows);
            }
        }
        *driver_row = RowNumber::from(u32::try_from(idx).unwrap_or(u32::MAX));
        return None;
    }
    while usize::try_from(u32::from(*driver_row)).unwrap_or(usize::MAX) < limit {
        let at = *driver_row;
        *driver_row = RowNumber::from(u32::from(at) + 1);
        let key = driving_key.at(at);
        if u64::from(key) == u64::MAX {
            continue;
        }
        let rows = partner.rows_of(partner_column, key).0;
        if !rows.is_empty() {
            return Some(rows);
        }
    }
    None
}

/// Advance the driving row cursor of a `CandidateCursorService::MatchingPair` to the next non-empty bucket.
#[inline]
fn fill_matching_bucket<'a, S>(
    driving_key: &S::Cursor<'a>,
    partner: &'a S,
    partner_column: ColumnNumber,
    driver_row: &mut RowNumber,
    driver_len: RowCount,
    buf: &mut Vec<RowNumber>,
) -> Presence
where
    S: TableRead,
{
    let limit = usize::from(driver_len);
    while usize::try_from(u32::from(*driver_row)).unwrap_or(usize::MAX) < limit {
        let at = *driver_row;
        *driver_row = RowNumber::from(u32::from(at) + 1);
        let key = driving_key.at(at);
        if u64::from(key) == u64::MAX {
            continue;
        }
        partner.matching(partner_column, key, buf);
        if !buf.is_empty() {
            return Presence::Present;
        }
    }
    Presence::Absent
}

/// Advance a `CandidateCursorService::MatchingPair` to its next matched tuple.
#[inline]
fn next_matching_pair_candidate<'s, S>(
    scan: &'s mut CandidateCursorService<'_, S>,
    previous_hit: RowHit,
) -> Option<&'s [RowNumber]>
where
    S: TableRead,
{
    let CandidateCursorService::MatchingPair {
        driving_key,
        partner,
        partner_column,
        direction,
        probe_mode,
        driver_row,
        driver_len,
        partner_rows,
        partner_index,
        current,
    } = scan
    else {
        return None;
    };
    if *probe_mode == ProbeMode::StopOnFirst && previous_hit == RowHit::Hit {
        *partner_index = Count::from(partner_rows.len());
    }
    loop {
        let offset = usize::from(*partner_index);
        if let Some(&other) = partner_rows.get(offset) {
            *partner_index = Count::from(offset + 1);
            let at = RowNumber::from(u32::from(*driver_row) - 1);
            *current = match direction {
                PairDirection::Reversed => [other, at],
                PairDirection::Forward => [at, other],
            };
            return Some(current.as_slice());
        }
        if fill_matching_bucket(
            driving_key,
            *partner,
            *partner_column,
            driver_row,
            *driver_len,
            partner_rows,
        ) == Presence::Absent
        {
            return None;
        }
        *partner_index = Count::from(0);
    }
}

/// Advance a `CandidateCursorService::Pair`, `MatchingPair`, or `LinearPair` to its next matched tuple.
#[inline]
fn next_pair_candidate<'s, S>(
    scan: &'s mut CandidateCursorService<'_, S>,
    previous_hit: RowHit,
) -> Option<&'s [RowNumber]>
where
    S: TableRead,
{
    if matches!(scan, CandidateCursorService::MatchingPair { .. }) {
        return next_matching_pair_candidate(scan, previous_hit);
    }
    match scan {
        CandidateCursorService::LinearPair {
            driving_key,
            partner_key,
            partner_len,
            direction,
            probe_mode,
            driver_row,
            driver_len,
            partner_row,
            active_key,
            current,
        } => {
            let p_limit = usize::from(*partner_len);
            if *probe_mode == ProbeMode::StopOnFirst && previous_hit == RowHit::Hit {
                *partner_row = RowNumber::from(u32::try_from(p_limit).unwrap_or(u32::MAX));
            }
            loop {
                if let Some(other) =
                    next_linear_literal(partner_key, *active_key, partner_row, *partner_len)
                {
                    let at = RowNumber::from(u32::from(*driver_row) - 1);
                    *current = match direction {
                        PairDirection::Reversed => [other, at],
                        PairDirection::Forward => [at, other],
                    };
                    return Some(current.as_slice());
                }
                let next_key = next_linear_driver(driving_key, driver_row, *driver_len)?;
                *active_key = next_key;
                *partner_row = RowNumber::from(0);
            }
        }
        CandidateCursorService::Pair {
            driving_key,
            partner,
            partner_column,
            direction,
            probe_mode,
            driver_row,
            driver_len,
            partner_rows,
            partner_index,
            current,
        } => {
            if *probe_mode == ProbeMode::StopOnFirst && previous_hit == RowHit::Hit {
                *partner_index = Count::from(partner_rows.len());
            }
            loop {
                let offset = usize::from(*partner_index);
                if let Some(&other) = partner_rows.get(offset) {
                    *partner_index = Count::from(offset + 1);
                    let at = RowNumber::from(u32::from(*driver_row) - 1);
                    *current = match direction {
                        PairDirection::Reversed => [other, at],
                        PairDirection::Forward => [at, other],
                    };
                    return Some(current.as_slice());
                }
                let rows = next_pair_bucket(
                    driving_key,
                    *partner,
                    *partner_column,
                    driver_row,
                    *driver_len,
                )?;
                *partner_rows = rows;
                *partner_index = Count::from(0);
            }
        }
        CandidateCursorService::MatchingPair { .. }
        | CandidateCursorService::Literal { .. }
        | CandidateCursorService::LinearLiteral { .. }
        | CandidateCursorService::OwnedLiteral { .. }
        | CandidateCursorService::All { .. } => None,
    }
}

/// Advance a Cartesian product scan over all sources.
fn advance_all<'s, S>(
    inputs: &[S],
    order: &[Count],
    probe_mode: ProbeMode,
    current: &'s mut Vec<RowNumber>,
    phase: &mut ScanPhase,
    previous_hit: RowHit,
) -> Result<Option<&'s [RowNumber]>, OperatorFault>
where
    S: TableRead,
{
    match *phase {
        ScanPhase::Exhausted => return Ok(None),
        ScanPhase::Initial => {
            *phase = ScanPhase::Advancing;
            return Ok(Some(current.as_slice()));
        }
        ScanPhase::Advancing => {}
    }
    let hit = previous_hit == RowHit::Hit;
    let mut advanced = false;
    for (depth, index) in order.iter().enumerate().rev() {
        let slot = usize::from(*index);
        let Some(position) = current.get_mut(slot) else {
            return Err(OperatorFault::MissingInput);
        };
        let Some(source) = inputs.get(slot) else {
            return Err(OperatorFault::MissingInput);
        };
        if !(probe_mode == ProbeMode::StopOnFirst && hit && depth == 1)
            && let Some(following) = u32::from(*position).checked_add(1)
            && usize::try_from(following).is_ok_and(|offset| offset < usize::from(source.rows()))
        {
            *position = following.into();
            advanced = true;
            break;
        }
        *position = 0.into();
    }
    if !advanced {
        *phase = ScanPhase::Exhausted;
        return Ok(None);
    }
    Ok(Some(current.as_slice()))
}

/// The two sides of one equality against the closure.
struct SeedEquality {
    /// Column read from a driving row.
    driver: ColumnNumber,
    /// Source or destination endpoint in the closure.
    closure: ColumnNumber,
}

/// Two literal column operands compare by their stored words only when their kinds agree.
fn equality_columns(predicate: &Scalar) -> Option<SeedEquality> {
    if !matches!(predicate, Scalar::Compare(Comparator::Equal, _, _)) {
        return None;
    }
    match candidates(predicate, 2.into()) {
        Candidates::Pair { left, right } => Some(SeedEquality {
            driver: left,
            closure: right,
        }),
        Candidates::All | Candidates::Literal { .. } | Candidates::Member { .. } => None,
    }
}

/// Relative selectivity priority of a cell domain for equality and join keys (`File` is lowest).
const fn key_priority(kind: CellKind) -> KeyPriority {
    KeyPriority(match kind {
        CellKind::Node => 5,
        CellKind::Span => 4,
        CellKind::Symbol => 3,
        CellKind::Number => 2,
        CellKind::Flag => 1,
        CellKind::File => 0,
    })
}

/// Extract the exact allowed literal words if `expr` constrains `(source, column)` to literal symbols.
fn column_member_words(
    expr: &Scalar,
    source_ordinal: SourceOrdinal,
    column: ColumnNumber,
    out: &mut Vec<LiteralWord>,
) -> ColumnWordsMatch {
    match expr {
        Scalar::Or(left, right) => {
            if column_member_words(left, source_ordinal, column, out) == ColumnWordsMatch::Matched
                && column_member_words(right, source_ordinal, column, out)
                    == ColumnWordsMatch::Matched
            {
                ColumnWordsMatch::Matched
            } else {
                ColumnWordsMatch::Unmatched
            }
        }
        Scalar::Compare(Comparator::Equal, lhs, rhs) => {
            for (first, second) in [(lhs.as_ref(), rhs.as_ref()), (rhs.as_ref(), lhs.as_ref())] {
                if let (
                    Scalar::Column(src, col, CellKind::Symbol),
                    Scalar::Value(CellKind::Symbol, key),
                ) = (first, second)
                    && *src == source_ordinal
                    && *col == column
                    && u64::from(*key) != u64::MAX
                {
                    out.push(LiteralWord(u64::from(*key)));
                    return ColumnWordsMatch::Matched;
                }
            }
            ColumnWordsMatch::Unmatched
        }
        Scalar::MemberSet(left, CellKind::Symbol, set, Membership::Inside) => {
            if let Scalar::Column(src, col, CellKind::Symbol) = left.as_ref()
                && *src == source_ordinal
                && *col == column
            {
                out.extend_from_slice(&set.words);
                return ColumnWordsMatch::Matched;
            }
            ColumnWordsMatch::Unmatched
        }
        Scalar::Member(left, items, Membership::Inside) => {
            if let Scalar::Column(src, col, CellKind::Symbol) = left.as_ref()
                && *src == source_ordinal
                && *col == column
            {
                for item in items {
                    let Scalar::Value(CellKind::Symbol, key) = item else {
                        return ColumnWordsMatch::Unmatched;
                    };
                    if u64::from(*key) != u64::MAX {
                        out.push(LiteralWord(u64::from(*key)));
                    }
                }
                return ColumnWordsMatch::Matched;
            }
            ColumnWordsMatch::Unmatched
        }
        Scalar::Column(..)
        | Scalar::Value(..)
        | Scalar::Compare(..)
        | Scalar::And(..)
        | Scalar::Not(_)
        | Scalar::Member(..)
        | Scalar::MemberSet(..)
        | Scalar::Test(..)
        | Scalar::RejectedPattern(..)
        | Scalar::Call(..) => ColumnWordsMatch::Unmatched,
    }
}

/// Extract `(column, kind)` and all allowed literal words from a homogeneous `Scalar::Or` chain.
fn or_candidate(expr: &Scalar, source_ordinal: SourceOrdinal) -> Option<ScoredCandidate> {
    let mut stack = vec![expr];
    let mut target: Option<(ColumnNumber, CellKind)> = None;
    let mut words = Vec::new();
    while let Some(current) = stack.pop() {
        match current {
            Scalar::Or(left, right) => {
                stack.push(right);
                stack.push(left);
            }
            leaf @ (Scalar::Column(..)
            | Scalar::Value(..)
            | Scalar::Compare(..)
            | Scalar::And(..)
            | Scalar::Not(_)
            | Scalar::Member(..)
            | Scalar::MemberSet(..)
            | Scalar::Test(..)
            | Scalar::RejectedPattern(..)
            | Scalar::Call(..)) => {
                let scored =
                    Option::<ScoredCandidate>::from(SourcePredicate(leaf, source_ordinal))?;
                let (col, kind) = match leaf {
                    Scalar::Compare(Comparator::Equal, lhs, rhs) => {
                        match (lhs.as_ref(), rhs.as_ref()) {
                            (Scalar::Column(src, column, kind), Scalar::Value(..))
                            | (Scalar::Value(..), Scalar::Column(src, column, kind))
                                if *src == source_ordinal =>
                            {
                                (*column, *kind)
                            }
                            _ => return None,
                        }
                    }
                    Scalar::MemberSet(left, _, _, Membership::Inside)
                    | Scalar::Member(left, _, Membership::Inside) => {
                        let Scalar::Column(src, column, kind) = left.as_ref() else {
                            return None;
                        };
                        if *src != source_ordinal {
                            return None;
                        }
                        (*column, *kind)
                    }
                    Scalar::Column(..)
                    | Scalar::Value(..)
                    | Scalar::Compare(..)
                    | Scalar::And(..)
                    | Scalar::Or(..)
                    | Scalar::Not(_)
                    | Scalar::Member(..)
                    | Scalar::MemberSet(..)
                    | Scalar::Test(..)
                    | Scalar::RejectedPattern(..)
                    | Scalar::Call(..) => return None,
                };
                if let Some((prev_col, prev_kind)) = target {
                    if prev_col != col || prev_kind != kind {
                        return None;
                    }
                } else {
                    target = Some((col, kind));
                }
                match scored.candidate {
                    Candidates::Literal { key, .. } => {
                        words.push(LiteralWord(u64::from(key)));
                    }
                    Candidates::Member { keys, .. } => {
                        words.extend_from_slice(&keys);
                    }
                    Candidates::All | Candidates::Pair { .. } => return None,
                }
            }
        }
    }
    let (column, col_kind) = target?;
    words.sort_unstable();
    words.dedup();
    let priority = key_priority(col_kind);
    Some(ScoredCandidate {
        priority,
        candidate: match words.as_slice() {
            [only] => Candidates::Literal {
                column,
                key: only.0.into(),
            },
            _ => Candidates::Member {
                column,
                keys: words.into(),
            },
        },
    })
}

impl<Owner: ObservationServicePort> SelectExecutionServicePort for Owner {
    fn plan_candidates(&self, condition: &Scalar, sources: Count) -> Candidates {
        let kit = self.operation_observer();
        let point = concat!(module_path!(), stringify!(::plan_candidates)).into();
        let start = kit.enter(point);
        let answer = candidates(condition, sources);
        let outcome = match &answer {
            Candidates::All => stringify!(All),
            Candidates::Literal { .. } => stringify!(Literal),
            Candidates::Member { .. } => stringify!(Member),
            Candidates::Pair { .. } => stringify!(Pair),
        };
        kit.outcome(point, outcome.into());
        kit.leave(start, &[]);
        answer
    }
}

/// Choose the highest-selectivity row source across ALL top-level `Scalar::And` conjuncts.
fn candidates(condition: &Scalar, sources: Count) -> Candidates {
    let Conjuncts(conjuncts) = Conjuncts::from(condition);
    match usize::from(sources) {
        1 => {
            let mut best: Option<((u8, u8, u8, usize), Candidates)> = None;
            for conjunct in conjuncts {
                let Some(scored) =
                    Option::<ScoredCandidate>::from(SourcePredicate(conjunct, 0.into()))
                else {
                    continue;
                };
                // Prefer non-File keys first, then Literal over Member, then higher CellKind priority, then fewer Member keys.
                let (non_file, is_literal, inv_len) = match &scored.candidate {
                    Candidates::Literal { .. } => {
                        (u8::from(scored.priority.0 > 0), 1_u8, usize::MAX)
                    }
                    Candidates::Member { keys, .. } => (
                        u8::from(scored.priority.0 > 0),
                        0_u8,
                        usize::MAX - keys.len(),
                    ),
                    Candidates::All | Candidates::Pair { .. } => continue,
                };
                let score = (non_file, is_literal, scored.priority.0, inv_len);
                if best.as_ref().is_none_or(|(prev, _)| score > *prev) {
                    best = Some((score, scored.candidate));
                }
            }
            best.map_or(Candidates::All, |(_, candidate)| candidate)
        }
        2 => {
            let mut best: Option<(KeyPriority, ColumnNumber, ColumnNumber)> = None;
            for conjunct in conjuncts {
                let Scalar::Compare(Comparator::Equal, lhs, rhs) = conjunct else {
                    continue;
                };
                for (first, second) in [(lhs.as_ref(), rhs.as_ref()), (rhs.as_ref(), lhs.as_ref())]
                {
                    if let (
                        Scalar::Column(lsrc, left, left_kind),
                        Scalar::Column(rsrc, right, right_kind),
                    ) = (first, second)
                        && usize::from(*lsrc) == 0
                        && usize::from(*rsrc) == 1
                        && left_kind == right_kind
                    {
                        let priority = key_priority(*left_kind);
                        if best.is_none_or(|(prev, _, _)| priority > prev) {
                            best = Some((priority, *left, *right));
                        }
                    }
                }
            }
            best.map_or(Candidates::All, |(_, left, right)| Candidates::Pair {
                left,
                right,
            })
        }
        _ => Candidates::All,
    }
}

impl<S: TableRead> CandidateInputsServicePort<S> for [S] {
    fn open_candidates_with_reach(
        &self,
        candidates: &Candidates,
        probe: &ProbeMark,
        reaches: [KeyReach; 2],
        phase: PairPhase,
    ) -> Result<impl CandidateCursorServicePort + '_, OperatorFault> {
        let (probe_mode, probe_reversed) = if self.len() == 2
            && let ProbeMark::Probed(index) = probe
        {
            match usize::from(*index) {
                0 => (ProbeMode::StopOnFirst, true),
                1 => (ProbeMode::StopOnFirst, false),
                _ => (ProbeMode::Exhaustive, false),
            }
        } else {
            (ProbeMode::Exhaustive, false)
        };
        match candidates {
            Candidates::Literal { column, key } => {
                let [source] = self else {
                    return Err(OperatorFault::ShapeMismatch);
                };
                if usize::from(source.rows()) <= SMALL_SINGLE_SCAN_LIMIT {
                    let col = source.column(*column);
                    if phase == PairPhase::CrossFile
                        || matches!(col.direct_slice(), DirectSlice::Contiguous(_))
                    {
                        return Ok(CandidateCursorService::LinearLiteral {
                            column: col,
                            key: *key,
                            row: RowNumber::from(0),
                            len: source.rows(),
                            current: [RowNumber::from(0)],
                        });
                    }
                }
                if reaches[0] == KeyReach::FilePieces {
                    let mut rows = Vec::new();
                    source.matching(*column, *key, &mut rows);
                    return Ok(CandidateCursorService::OwnedLiteral {
                        rows,
                        index: Count::from(0),
                        current: [RowNumber::from(0)],
                    });
                }
                Ok(CandidateCursorService::Literal {
                    rows: source.rows_of(*column, *key).0,
                    index: Count::from(0),
                    current: [RowNumber::from(0)],
                })
            }
            Candidates::Member { column, keys } => {
                let [source] = self else {
                    return Err(OperatorFault::ShapeMismatch);
                };
                Ok(open_member(source, *column, keys, reaches[0], phase))
            }
            Candidates::Pair { left, right } => {
                let [lhs, rhs] = self else {
                    return Err(OperatorFault::ShapeMismatch);
                };
                let probe_direction = if probe_reversed {
                    PairDirection::Reversed
                } else {
                    PairDirection::Forward
                };
                open_pair_candidates(
                    lhs,
                    rhs,
                    [*left, *right],
                    probe_mode,
                    probe_direction,
                    reaches,
                    phase,
                )
            }
            Candidates::All => {
                let mut order = (0..self.len()).map(Count::from).collect::<Vec<_>>();
                if probe_reversed && let [first, second] = order.as_mut_slice() {
                    std::mem::swap(first, second);
                }
                Ok(CandidateCursorService::All {
                    inputs: self,
                    order,
                    probe_mode,
                    current: vec![RowNumber::from(0); self.len()],
                    phase: ScanPhase::Initial,
                })
            }
        }
    }
}

impl<S: TableRead> CandidateCursorServicePort for CandidateCursorService<'_, S> {
    #[cfg(test)]
    fn pair_direction(&self) -> Option<PairDirection> {
        match self {
            CandidateCursorService::Pair { direction, .. }
            | CandidateCursorService::MatchingPair { direction, .. }
            | CandidateCursorService::LinearPair { direction, .. } => Some(*direction),
            CandidateCursorService::Literal { .. }
            | CandidateCursorService::LinearLiteral { .. }
            | CandidateCursorService::OwnedLiteral { .. }
            | CandidateCursorService::All { .. } => None,
        }
    }
    #[inline]
    fn next_candidate(
        &mut self,
        previous_hit: RowHit,
    ) -> Result<Option<&[RowNumber]>, OperatorFault> {
        match self {
            CandidateCursorService::Literal {
                rows,
                index,
                current,
            } => {
                let offset = usize::from(*index);
                let Some(&at) = rows.get(offset) else {
                    return Ok(None);
                };
                *index = Count::from(offset + 1);
                current[0] = at;
                Ok(Some(current.as_slice()))
            }
            CandidateCursorService::LinearLiteral {
                column,
                key,
                row,
                len,
                current,
            } => {
                let Some(at) = next_linear_literal(column, *key, row, *len) else {
                    return Ok(None);
                };
                current[0] = at;
                Ok(Some(current.as_slice()))
            }
            CandidateCursorService::OwnedLiteral {
                rows,
                index,
                current,
            } => {
                let offset = usize::from(*index);
                let Some(&at) = rows.get(offset) else {
                    return Ok(None);
                };
                *index = Count::from(offset + 1);
                current[0] = at;
                Ok(Some(current.as_slice()))
            }
            CandidateCursorService::LinearPair { .. }
            | CandidateCursorService::Pair { .. }
            | CandidateCursorService::MatchingPair { .. } => {
                Ok(next_pair_candidate(self, previous_hit))
            }
            CandidateCursorService::All {
                inputs,
                order,
                probe_mode,
                current,
                phase,
            } => advance_all(inputs, order, *probe_mode, current, phase, previous_hit),
        }
    }
}

impl<'a> From<SeedJoin<'a, '_>> for Option<SeedProjection<'a>> {
    fn from(SeedJoin(selection, arguments): SeedJoin<'a, '_>) -> Self {
        if !matches!(arguments.probe, ProbeMark::Unmarked)
            || !matches!(arguments.count, CountMark::Unmarked)
            || !selection
                .values
                .iter()
                .all(|value| matches!(value, Scalar::Column(..)))
        {
            return None;
        }
        let (key, residual) = if let Scalar::And(first, second) = &selection.condition {
            let one = equality_columns(first)?;
            let two = equality_columns(second)?;
            match (u32::from(one.closure), u32::from(two.closure)) {
                (0, 1) => (one.driver, Some(two.driver)),
                (1, 0) => (two.driver, Some(one.driver)),
                _ => return None,
            }
        } else {
            let pair = equality_columns(&selection.condition)?;
            if u32::from(pair.closure) != 0 {
                return None;
            }
            (pair.driver, None)
        };
        Some(SeedProjection {
            key,
            residual,
            terms: &selection.values,
        })
    }
}

impl<'a> From<&'a Selection> for Option<&'a BoundComparison> {
    fn from(selection: &'a Selection) -> Self {
        crate::compare::service::matcher(&selection.condition).or_else(|| {
            selection
                .values
                .iter()
                .find_map(crate::compare::service::matcher)
        })
    }
}

/// Fork the resolved expressions while dropping references to another worker's answer slots.
impl From<&Selection> for Selection {
    fn from(selection: &Selection) -> Self {
        Selection {
            admission: selection.admission.clone(),
            candidates: selection.candidates.clone(),
            multiplicity: selection.multiplicity,
            condition: crate::compare::service::fork(&selection.condition),
            values: selection
                .values
                .iter()
                .map(crate::compare::service::fork)
                .collect(),
        }
    }
}

impl From<ProjectionKey<'_>> for Option<ProjectedColumn> {
    fn from(ProjectionKey(selection, column): ProjectionKey<'_>) -> Self {
        if !selection
            .values
            .iter()
            .all(|value| matches!(value, Scalar::Column(..)))
        {
            return None;
        }
        let Ok(index) = usize::try_from(u32::from(column)) else {
            return None;
        };
        Self::from(selection.values.get(index)?)
    }
}

/// Collect left-to-right conjunction leaves into a single buffer.
fn collect_conjuncts<'a>(term: &'a Scalar, out: &mut Vec<&'a Scalar>) {
    match term {
        Scalar::And(left, right) => {
            collect_conjuncts(left, out);
            collect_conjuncts(right, out);
        }
        Scalar::Column(..)
        | Scalar::Value(..)
        | Scalar::Compare(..)
        | Scalar::Or(..)
        | Scalar::Not(_)
        | Scalar::Member(..)
        | Scalar::MemberSet(..)
        | Scalar::Test(..)
        | Scalar::RejectedPattern(..)
        | Scalar::Call(..) => out.push(term),
    }
}
impl<'a> From<&'a Scalar> for Conjuncts<'a> {
    fn from(term: &'a Scalar) -> Self {
        let mut out = Vec::new();
        collect_conjuncts(term, &mut out);
        Self(out)
    }
}

impl From<&Scalar> for Option<SourceMask> {
    fn from(term: &Scalar) -> Self {
        match term {
            Scalar::Column(source, _, _) => {
                let idx = usize::from(*source);
                (idx < 64).then(|| SourceMask(1_u64 << idx))
            }
            Scalar::Value(..) => Some(SourceMask(0)),
            Scalar::Compare(_, left, right)
            | Scalar::And(left, right)
            | Scalar::Or(left, right) => Some(SourceMask(
                Self::from(left.as_ref())?.0 | Self::from(right.as_ref())?.0,
            )),
            Scalar::Not(inner) | Scalar::Test(_, inner, _) | Scalar::MemberSet(inner, ..) => {
                Self::from(inner.as_ref())
            }
            Scalar::Member(inner, items, _) => {
                let mut mask = Self::from(inner.as_ref())?.0;
                for item in items {
                    mask |= Self::from(item)?.0;
                }
                Some(SourceMask(mask))
            }
            Scalar::Call(_, items) | Scalar::RejectedPattern(_, _, items) => {
                let mut mask = 0_u64;
                for item in items {
                    mask |= Self::from(item)?.0;
                }
                Some(SourceMask(mask))
            }
        }
    }
}
impl From<&Scalar> for Fallibility {
    fn from(term: &Scalar) -> Self {
        let fallible = match term {
            Scalar::RejectedPattern(..) => true,
            Scalar::Call(function, items) => {
                *function == Function::Matches
                    || items
                        .iter()
                        .any(|item| Self::from(item) == Fallibility::Fallible)
            }
            Scalar::Compare(_, left, right)
            | Scalar::And(left, right)
            | Scalar::Or(left, right) => {
                Self::from(left.as_ref()) == Fallibility::Fallible
                    || Self::from(right.as_ref()) == Fallibility::Fallible
            }
            Scalar::Not(inner) | Scalar::Test(_, inner, _) | Scalar::MemberSet(inner, ..) => {
                Self::from(inner.as_ref()) == Fallibility::Fallible
            }
            Scalar::Member(inner, items, _) => {
                Self::from(inner.as_ref()) == Fallibility::Fallible
                    || items
                        .iter()
                        .any(|item| Self::from(item) == Fallibility::Fallible)
            }
            Scalar::Column(..) | Scalar::Value(..) => false,
        };
        if fallible {
            Fallibility::Fallible
        } else {
            Fallibility::Pure
        }
    }
}
impl From<ColumnPredicate<'_>> for ColumnWordsMatch {
    fn from(ColumnPredicate(term, source_ordinal, column): ColumnPredicate<'_>) -> Self {
        let mut scratch = Vec::new();
        column_member_words(term, source_ordinal, column, &mut scratch)
    }
}
impl From<SourcePredicate<'_>> for Option<ScoredCandidate> {
    fn from(SourcePredicate(term, source_ordinal): SourcePredicate<'_>) -> Self {
        match term {
            Scalar::Or(..) => or_candidate(term, source_ordinal),
            Scalar::Compare(Comparator::Equal, lhs, rhs) => {
                for (first, second) in [(lhs.as_ref(), rhs.as_ref()), (rhs.as_ref(), lhs.as_ref())]
                {
                    if let (Scalar::Column(src, column, col_kind), Scalar::Value(val_kind, key)) =
                        (first, second)
                        && *src == source_ordinal
                        && col_kind == val_kind
                        && u64::from(*key) != u64::MAX
                    {
                        return Some(ScoredCandidate {
                            priority: key_priority(*col_kind),
                            candidate: Candidates::Literal {
                                column: *column,
                                key: *key,
                            },
                        });
                    }
                }
                None
            }
            Scalar::MemberSet(left, val_kind, set, Membership::Inside) => {
                if let Scalar::Column(src, column, col_kind) = left.as_ref()
                    && *src == source_ordinal
                    && col_kind == val_kind
                {
                    let priority = key_priority(*col_kind);
                    return Some(ScoredCandidate {
                        priority,
                        candidate: match set.words.as_ref() {
                            [only] => Candidates::Literal {
                                column: *column,
                                key: only.0.into(),
                            },
                            _ => Candidates::Member {
                                column: *column,
                                keys: Arc::clone(&set.words),
                            },
                        },
                    });
                }
                None
            }
            Scalar::Member(left, items, Membership::Inside) => {
                if let Scalar::Column(src, column, col_kind) = left.as_ref()
                    && *src == source_ordinal
                {
                    let mut words = Vec::with_capacity(items.len());
                    for item in items {
                        let Scalar::Value(val_kind, key) = item else {
                            return None;
                        };
                        if val_kind != col_kind {
                            return None;
                        }
                        if u64::from(*key) != u64::MAX {
                            words.push(LiteralWord(u64::from(*key)));
                        }
                    }
                    words.sort_unstable();
                    words.dedup();
                    let priority = key_priority(*col_kind);
                    return Some(ScoredCandidate {
                        priority,
                        candidate: match words.as_slice() {
                            [only] => Candidates::Literal {
                                column: *column,
                                key: only.0.into(),
                            },
                            _ => Candidates::Member {
                                column: *column,
                                keys: words.into(),
                            },
                        },
                    });
                }
                None
            }
            Scalar::Column(..)
            | Scalar::Value(..)
            | Scalar::Compare(..)
            | Scalar::And(..)
            | Scalar::Not(_)
            | Scalar::Member(..)
            | Scalar::MemberSet(..)
            | Scalar::Test(..)
            | Scalar::RejectedPattern(..)
            | Scalar::Call(..) => None,
        }
    }
}
impl From<&Scalar> for Option<ProjectedColumn> {
    fn from(term: &Scalar) -> Self {
        if let Scalar::Column(source, column, _) = term {
            Some(ProjectedColumn {
                source: *source,
                column: *column,
            })
        } else {
            None
        }
    }
}
impl From<ColumnPredicate<'_>> for Option<Vec<LiteralWord>> {
    fn from(ColumnPredicate(term, source_ordinal, column): ColumnPredicate<'_>) -> Self {
        let mut allowed: Option<Vec<LiteralWord>> = None;
        let mut scratch = Vec::new();
        let Conjuncts(conjuncts) = Conjuncts::from(term);
        for conjunct in conjuncts {
            scratch.clear();
            if column_member_words(conjunct, source_ordinal, column, &mut scratch)
                != ColumnWordsMatch::Matched
            {
                continue;
            }
            scratch.sort_unstable();
            scratch.dedup();
            if let Some(current) = &mut allowed {
                current.retain(|word| scratch.binary_search(word).is_ok());
            } else {
                allowed = Some(scratch.clone());
            }
        }
        allowed
    }
}
