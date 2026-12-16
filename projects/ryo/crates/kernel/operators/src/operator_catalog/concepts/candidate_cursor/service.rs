//! Scan bound linear, indexed, piece-routed and Cartesian candidates.
use super::interface::CandidateCursorServicePort;
use crate::compare::types::LiteralWord;
use crate::kernels::concepts::band::schema::PairPhase;
use crate::operator_catalog::collections::operators::select::types::Candidates;
use crate::operator_catalog::concepts::select_execution::schema::{
    PairDirection, ProbeMode, ScanPhase,
};
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::column_read::interface::ColumnReadServicePort;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{
    CellWord, Count, DirectSlice, KeyReach, RowCount, RowHit, RowNumber,
};
use ryo_table::table_read::interface::TableReadServicePort as TableRead;
use std::borrow::Cow;

/// Maximum contiguous single-source row count scanned linearly before `rows_of`.
const SMALL_SINGLE_SCAN_LIMIT: usize = 16;

/// Maximum contiguous partner row count scanned linearly in `Partner::Linear`.
const SMALL_PAIR_PARTNER_LIMIT: usize = 4;

/// Maximum `driver_rows * partner_rows` product scanned linearly in `Partner::Linear`.
const SMALL_PAIR_PRODUCT_LIMIT: usize = 64;

/// Current position and bound column for a sequential key scan.
struct KeyRows<C> {
    /// Opened once when selecting this scan.
    column: C,
    /// First unread row.
    row: RowNumber,
    /// Number of rows in the source.
    len: RowCount,
}

impl<C: ColumnReadServicePort> KeyRows<C> {
    /// Find the next matching row in a linear literal column scan.
    fn next_literal(&mut self, key: CellWord) -> Option<RowNumber> {
        let Self { column, row, len } = self;
        let limit = usize::from(*len);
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
    fn next_driver(&mut self) -> Option<CellWord> {
        let Self {
            column: driving_key,
            row: driver_row,
            len: driver_len,
        } = self;
        let limit = usize::from(*driver_len);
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
}

/// Open a single-source multi-key postings scan, scanning linearly on tiny tables, routing through
/// `find` for `FilePieces` columns, or borrowing directly via `rows_of`.
fn open_member<'a, S>(
    source: &'a S,
    column: ColumnNumber,
    keys: &[LiteralWord],
    reach: KeyReach,
    phase: PairPhase,
) -> Cow<'a, [RowNumber]>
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
                return Cow::Owned(matched);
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
                return Cow::Owned(matched);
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
        return Cow::Owned(rows);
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
        Cow::Owned(rows)
    } else {
        Cow::Borrowed(single.unwrap_or(&[]))
    }
}

/// A partner selected once per join. Piece-local matches reuse one buffer across all driving keys.
enum Partner<'a, S: TableRead> {
    /// Scan a small partner directly without building an index.
    Linear {
        /// Bound partner key and search position.
        rows: KeyRows<S::Cursor<'a>>,
        /// Driving key for this search.
        key: CellWord,
    },
    /// Postings borrowed directly from an indexed partner.
    Indexed {
        /// Partner providing the index.
        reader: &'a S,
        /// Column compared with the driving key.
        column: ColumnNumber,
        /// Remaining postings for the active key.
        remaining: &'a [RowNumber],
    },
    /// A file-spanning key must be looked up in every relevant piece.
    Pieces {
        /// Piece-aware partner.
        reader: &'a S,
        /// Key column of the partner.
        column: ColumnNumber,
        /// Reusable storage for the current key.
        rows: Vec<RowNumber>,
        /// First unread position in the buffer.
        index: usize,
    },
}

impl<S: TableRead> Partner<'_, S> {
    /// Start a new key search without retaining any match from the preceding key.
    #[inline]
    fn seek(&mut self, word: CellWord) {
        match self {
            Self::Linear { rows, key } => {
                *key = word;
                rows.row = 0.into();
            }
            Self::Indexed {
                reader,
                column,
                remaining,
            } => {
                *remaining = reader.rows_of(*column, word).0;
            }
            Self::Pieces {
                reader,
                column,
                rows,
                index,
            } => {
                reader.matching(*column, word, rows);
                *index = 0;
            }
        }
    }

    /// A successful probe retires the current bucket even when there is no next driving key.
    #[inline]
    fn skip_remaining(&mut self) {
        match self {
            Self::Linear { rows, .. } => {
                rows.row = u32::try_from(usize::from(rows.len))
                    .unwrap_or(u32::MAX)
                    .into();
            }
            Self::Indexed { remaining, .. } => *remaining = &[],
            Self::Pieces { rows, index, .. } => *index = rows.len(),
        }
    }

    /// Consume one match for the active key.
    #[inline]
    fn take_match(&mut self) -> Option<RowNumber> {
        match self {
            Self::Linear { rows, key } => rows.next_literal(*key),
            Self::Indexed { remaining, .. } => {
                let (&row, tail) = remaining.split_first()?;
                *remaining = tail;
                Some(row)
            }
            Self::Pieces { rows, index, .. } => {
                let row = *rows.get(*index)?;
                *index += 1;
                Some(row)
            }
        }
    }
}

/// The driver and partner retained for a two-source equality predicate.
struct Join<'a, S: TableRead> {
    /// Driver skips null keys.
    driver: KeyRows<S::Cursor<'a>>,
    /// Bound index or linear search on the other side.
    partner: Partner<'a, S>,
    /// Map joined rows back to the written source order.
    direction: PairDirection,
}
impl<'a, S: TableRead> Join<'a, S> {
    /// Choose the driver and bind both key columns before the first probe.
    fn new(
        inputs: &'a [S],
        columns: [ColumnNumber; 2],
        mode: ProbeMode,
        direction: PairDirection,
        reaches: [KeyReach; 2],
        phase: PairPhase,
    ) -> Result<Self, OperatorFault> {
        let [left, right] = columns;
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
            PairDirection::Reversed => (rhs, lhs, right, left, reaches[0]),
            PairDirection::Forward => (lhs, rhs, left, right, reaches[1]),
        };
        let driver_count = usize::from(source.rows());
        let partner_count = usize::from(other.rows());
        let _checked =
            u32::try_from(driver_count).map_err(|_overflow| OperatorFault::ShapeMismatch)?;
        let tiny = (partner_count <= SMALL_PAIR_PARTNER_LIMIT
            || driver_count.saturating_mul(partner_count) <= SMALL_PAIR_PRODUCT_LIMIT)
            .then(|| other.column(column))
            .filter(|cursor| {
                phase == PairPhase::CrossFile
                    || matches!(cursor.direct_slice(), DirectSlice::Contiguous(_))
            });
        let partner = if let Some(cursor) = tiny {
            let end =
                u32::try_from(partner_count).map_err(|_overflow| OperatorFault::ShapeMismatch)?;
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
                index: 0,
            }
        } else {
            Partner::Indexed {
                reader: other,
                column,
                remaining: &[],
            }
        };
        Ok(Self {
            driver: KeyRows {
                column: source.column(key),
                row: 0.into(),
                len: source.rows(),
            },
            partner,
            direction: driving,
        })
    }
    /// Return the next matching pair in authored source order.
    #[inline]
    fn next_pair(&mut self, mode: ProbeMode, previous_hit: RowHit) -> Option<[RowNumber; 2]> {
        let Self {
            driver,
            partner,
            direction,
        } = self;
        let skip = mode == ProbeMode::StopOnFirst && previous_hit == RowHit::Hit;
        if skip {
            partner.skip_remaining();
        }
        let other = loop {
            if let Some(row) = partner.take_match() {
                break row;
            }
            let word = driver.next_driver()?;
            partner.seek(word);
        };
        let at = RowNumber::from(u32::from(driver.row) - 1);
        Some(match direction {
            PairDirection::Reversed => [other, at],
            PairDirection::Forward => [at, other],
        })
    }
}

/// Per-path positions and source loans. The cursor owns the probe policy and output tuple.
enum Scan<'a, S: TableRead> {
    /// One or several equality postings in source order.
    Postings {
        /// Borrowed for one posting list and owned for a merged result.
        rows: Cow<'a, [RowNumber]>,
        /// First unvisited row in the list.
        index: usize,
    },
    /// Linear equality lookup on a small source.
    Literal {
        /// Bound key column.
        rows: KeyRows<S::Cursor<'a>>,
        /// Required literal.
        key: CellWord,
    },
    /// Two-source equijoin in chosen driving order.
    Pair(Join<'a, S>),
    /// Cartesian scan over all sources.
    All {
        /// Input readers in source order.
        inputs: &'a [S],
        /// Iteration order with the probed partner last.
        order: Vec<Count>,
        /// Current tuple, indexed by source.
        current: Vec<RowNumber>,
        /// Odometer lifecycle.
        phase: ScanPhase,
    },
}

/// One cursor retains the chosen readers, hit policy and reusable output tuple.
pub(super) struct CandidateCursorService<'a, S: TableRead> {
    /// Physical access path for these inputs.
    scan: Scan<'a, S>,
    /// Whether the previous hit ends the current driver row.
    mode: ProbeMode,
    /// Borrowed by the consumer until the next step of a single- or two-source scan.
    current: [RowNumber; 2],
}

impl<'a, S: TableRead> CandidateCursorService<'a, S> {
    /// Bind all columns and choose the access path before the first row.
    pub(super) fn new(
        inputs: &'a [S],
        candidates: &Candidates,
        mode: ProbeMode,
        direction: PairDirection,
        reaches: [KeyReach; 2],
        phase: PairPhase,
    ) -> Result<Self, OperatorFault> {
        let scan = match candidates {
            Candidates::Literal { column, key } => {
                let [source] = inputs else {
                    return Err(OperatorFault::ShapeMismatch);
                };
                let tiny = (usize::from(source.rows()) <= SMALL_SINGLE_SCAN_LIMIT)
                    .then(|| source.column(*column))
                    .filter(|cursor| {
                        phase == PairPhase::CrossFile
                            || matches!(cursor.direct_slice(), DirectSlice::Contiguous(_))
                    });
                if let Some(cursor) = tiny {
                    Scan::Literal {
                        rows: KeyRows {
                            column: cursor,
                            row: 0.into(),
                            len: source.rows(),
                        },
                        key: *key,
                    }
                } else {
                    let rows = if reaches[0] == KeyReach::FilePieces {
                        let mut values = Vec::new();
                        source.matching(*column, *key, &mut values);
                        Cow::Owned(values)
                    } else {
                        Cow::Borrowed(source.rows_of(*column, *key).0)
                    };
                    Scan::Postings { rows, index: 0 }
                }
            }
            Candidates::Member { column, keys } => {
                let [source] = inputs else {
                    return Err(OperatorFault::ShapeMismatch);
                };
                Scan::Postings {
                    rows: open_member(source, *column, keys, reaches[0], phase),
                    index: 0,
                }
            }
            Candidates::Pair { left, right } => Scan::Pair(Join::new(
                inputs,
                [*left, *right],
                mode,
                direction,
                reaches,
                phase,
            )?),
            Candidates::All => {
                let mut order = (0..inputs.len()).map(Count::from).collect::<Vec<_>>();
                if direction == PairDirection::Reversed
                    && let [first, second] = order.as_mut_slice()
                {
                    std::mem::swap(first, second);
                }
                Scan::All {
                    inputs,
                    order,
                    current: vec![RowNumber::from(0); inputs.len()],
                    phase: ScanPhase::Initial,
                }
            }
        };
        Ok(Self {
            scan,
            mode,
            current: [0.into(); 2],
        })
    }
}

impl<S: TableRead> CandidateCursorServicePort for CandidateCursorService<'_, S> {
    #[inline]
    fn next_candidate(
        &mut self,
        previous_hit: RowHit,
    ) -> Result<Option<&[RowNumber]>, OperatorFault> {
        let skip = self.mode == ProbeMode::StopOnFirst && previous_hit == RowHit::Hit;
        match &mut self.scan {
            Scan::Postings { rows, index } => {
                let Some(&row) = rows.get(*index) else {
                    return Ok(None);
                };
                *index += 1;
                self.current[0] = row;
                Ok(Some(&self.current[..1]))
            }
            Scan::Literal { rows, key } => {
                let Some(row) = rows.next_literal(*key) else {
                    return Ok(None);
                };
                self.current[0] = row;
                Ok(Some(&self.current[..1]))
            }
            Scan::Pair(join) => {
                let Some(tuple) = join.next_pair(self.mode, previous_hit) else {
                    return Ok(None);
                };
                self.current = tuple;
                Ok(Some(&self.current))
            }
            Scan::All {
                inputs,
                order,
                current,
                phase,
            } => {
                match *phase {
                    ScanPhase::Exhausted => return Ok(None),
                    ScanPhase::Initial => {
                        *phase = ScanPhase::Advancing;
                        return Ok(Some(current.as_slice()));
                    }
                    ScanPhase::Advancing => {}
                }

                let mut advanced = false;
                for (depth, index) in order.iter().enumerate().rev() {
                    let slot = usize::from(*index);
                    let Some(position) = current.get_mut(slot) else {
                        return Err(OperatorFault::MissingInput);
                    };
                    let Some(source) = inputs.get(slot) else {
                        return Err(OperatorFault::MissingInput);
                    };
                    if !(skip && depth == 1)
                        && let Some(following) = u32::from(*position).checked_add(1)
                        && usize::try_from(following)
                            .is_ok_and(|offset| offset < usize::from(source.rows()))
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
        }
    }
}
