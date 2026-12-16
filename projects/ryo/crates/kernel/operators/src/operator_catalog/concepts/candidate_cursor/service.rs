//! Scan bound linear, indexed, piece-routed and Cartesian candidates.
use super::interface::{CandidateCursorServicePort, CandidateRowsServicePort};
use super::schema::{BoundScan, CandidateScanPath, CandidateStep, MembershipCandidates};
use super::types::{JoinCandidates, KeyRows, Partner};
use crate::compare::types::LiteralWord;
use crate::kernels::concepts::band::schema::PairPhase;
use crate::operator_catalog::concepts::select_execution::schema::{
    PairDirection, ProbeMode, ScanPhase,
};
use instrumentation::Instruments;
use ryo_table::column_read::interface::ColumnReadServicePort;
use ryo_table::table::types::{CellWord, Count, DirectSlice, KeyReach, RowHit, RowNumber};
use ryo_table::table_read::interface::TableReadServicePort as TableRead;
use std::borrow::Cow;

/// Maximum contiguous single-source row count scanned linearly before `rows_of`.
const SMALL_SINGLE_SCAN_LIMIT: usize = 16;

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

impl<'a, S: TableRead> MembershipCandidates<'a, '_, S> {
    /// Scan tiny tables or merge index postings, borrowing when only one list is nonempty.
    fn postings(self) -> Cow<'a, [RowNumber]> {
        let Self {
            source,
            column,
            keys,
            reach,
            phase,
        } = self;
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
            let slice = TableRead::rows_of(source, column, key.0.into()).0;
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
                *remaining = TableRead::rows_of(*reader, *column, word).0;
            }
            Self::Pieces {
                reader,
                column,
                rows,
                index,
            } => {
                TableRead::matching(*reader, *column, word, rows);
                *index = 0_usize.into();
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
            Self::Pieces { rows, index, .. } => *index = rows.len().into(),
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
                let row = *rows.get(usize::from(*index))?;
                *index = (usize::from(*index) + 1).into();
                Some(row)
            }
        }
    }
}

impl<S: TableRead> JoinCandidates<'_, S> {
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
    /// The source product contains no tuples.
    Empty,
    /// One or several equality postings in source order.
    Postings {
        /// Borrowed for one posting list and owned for a merged result.
        rows: Cow<'a, [RowNumber]>,
        /// First unvisited row in the list.
        index: Count,
    },
    /// Linear equality lookup on a small source.
    Literal {
        /// Bound key column.
        rows: KeyRows<S::Cursor<'a>>,
        /// Required literal.
        key: CellWord,
    },
    /// Two-source equijoin in chosen driving order.
    Pair(JoinCandidates<'a, S>),
    /// Cartesian scan over all sources.
    All {
        /// Input readers in source order.
        inputs: &'a [S],
        /// Advance the probed partner first without reordering the output tuple.
        direction: PairDirection,
        /// Current tuple, indexed by source.
        current: Vec<RowNumber>,
        /// Odometer lifecycle.
        phase: ScanPhase,
    },
}

/// The selected worker records each open. Only the active cursor holds scan state.
#[derive(Clone)]
pub(super) struct CandidateCursorService<State> {
    /// The worker's instruments before binding, or the validated cursor position during a scan.
    state: State,
}
impl<I: Instruments> CandidateCursorService<I> {
    /// Retain the recorder without retaining a scan.
    pub(super) const fn new(kit: I) -> Self {
        Self { state: kit }
    }
}
impl<I: Instruments> CandidateCursorServicePort for CandidateCursorService<I> {
    type Kit = I;
    fn observer(&self) -> &Self::Kit {
        &self.state
    }
    type Scan<'a, 'q, S: TableRead + 'a>
        = BoundScan<'a, 'q, S>
    where
        Self: 'a;
    type CandidateCursor<'a, S: TableRead + 'a>
        = CandidateCursorService<CursorPosition<'a, S>>
    where
        Self: 'a;
}
/// One cursor retains the chosen readers, hit policy and reusable output tuple.
pub(super) struct CursorPosition<'a, S: TableRead> {
    /// Physical access path for these inputs.
    scan: Scan<'a, S>,
    /// Whether the previous hit ends the current driver row.
    mode: ProbeMode,
    /// Borrowed by the consumer until the next step of a single- or two-source scan.
    current: [RowNumber; 2],
}

impl<'a, 'q, W: CandidateCursorServicePort, S: TableRead> From<(&'a W, BoundScan<'a, 'q, S>)>
    for CandidateCursorService<CursorPosition<'a, S>>
{
    /// Bind the selected columns once. The cursor then needs only the input readers.
    fn from((worker, bound): (&'a W, BoundScan<'a, 'q, S>)) -> Self {
        let kit = worker.observer();
        let BoundScan { path, mode } = bound;
        let point = concat!(module_path!(), stringify!(::open)).into();
        let scan = kit.measure(point, || match path {
            CandidateScanPath::Literal {
                source,
                column,
                key,
                reach,
                phase,
            } => {
                let tiny = (usize::from(source.rows()) <= SMALL_SINGLE_SCAN_LIMIT)
                    .then(|| source.column(column))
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
                        key,
                    }
                } else {
                    let rows = if reach == KeyReach::FilePieces {
                        let mut values = Vec::new();
                        TableRead::matching(source, column, key, &mut values);
                        Cow::Owned(values)
                    } else {
                        Cow::Borrowed(TableRead::rows_of(source, column, key).0)
                    };
                    Scan::Postings {
                        rows,
                        index: 0_usize.into(),
                    }
                }
            }

            CandidateScanPath::Membership(member) => Scan::Postings {
                rows: member.postings(),
                index: 0_usize.into(),
            },
            CandidateScanPath::Pair {
                source,
                key,
                partner,
                driving,
            } => Scan::Pair(JoinCandidates {
                driver: KeyRows {
                    column: source.column(key),
                    row: 0.into(),
                    len: source.rows(),
                },
                partner,
                direction: driving,
            }),
            CandidateScanPath::All(inputs, direction) => Scan::All {
                inputs,
                direction,
                current: vec![RowNumber::from(0); inputs.len()],
                phase: ScanPhase::Initial,
            },
            CandidateScanPath::Empty => Scan::Empty,
        });
        Self {
            state: CursorPosition {
                scan,
                mode,
                current: [0.into(); 2],
            },
        }
    }
}
impl<S: TableRead> CandidateRowsServicePort for CandidateCursorService<CursorPosition<'_, S>> {
    #[inline]
    fn next_candidate(&mut self, previous_hit: RowHit) -> CandidateStep<'_> {
        let cursor = &mut self.state;
        let skip = cursor.mode == ProbeMode::StopOnFirst && previous_hit == RowHit::Hit;
        match &mut cursor.scan {
            Scan::Empty => CandidateStep::Exhausted,
            Scan::Postings { rows, index } => {
                let Some(&row) = rows.get(usize::from(*index)) else {
                    return CandidateStep::Exhausted;
                };
                *index = (usize::from(*index) + 1).into();
                cursor.current[0] = row;
                CandidateStep::Tuple(&cursor.current[..1])
            }
            Scan::Literal { rows, key } => {
                let Some(row) = rows.next_literal(*key) else {
                    return CandidateStep::Exhausted;
                };
                cursor.current[0] = row;
                CandidateStep::Tuple(&cursor.current[..1])
            }
            Scan::Pair(join) => {
                let Some(tuple) = join.next_pair(cursor.mode, previous_hit) else {
                    return CandidateStep::Exhausted;
                };
                cursor.current = tuple;
                CandidateStep::Tuple(&cursor.current)
            }
            Scan::All {
                inputs,
                direction,
                current,
                phase,
            } => {
                match *phase {
                    ScanPhase::Exhausted => return CandidateStep::Exhausted,
                    ScanPhase::Initial => {
                        *phase = ScanPhase::Advancing;
                        return CandidateStep::Tuple(current.as_slice());
                    }
                    ScanPhase::Advancing => {}
                }

                let mut columns = current.iter_mut().zip(inputs.iter());
                // Only a two-source probe can reverse direction or skip its partner.
                let mut skip_partner = skip;
                while let Some((position, source)) = match direction {
                    PairDirection::Forward => columns.next_back(),
                    PairDirection::Reversed => columns.next(),
                } {
                    if !skip_partner
                        && let Some(following) = u32::from(*position).checked_add(1)
                        && usize::try_from(following)
                            .is_ok_and(|offset| offset < usize::from(source.rows()))
                    {
                        *position = following.into();
                        return CandidateStep::Tuple(current.as_slice());
                    }
                    skip_partner = false;
                    *position = 0.into();
                }
                *phase = ScanPhase::Exhausted;
                CandidateStep::Exhausted
            }
        }
    }
}
