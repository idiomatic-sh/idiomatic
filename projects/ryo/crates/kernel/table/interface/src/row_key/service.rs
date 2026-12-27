//! Build and borrow row keys for ordered grouping.

use super::constants::INLINE;
use super::interface::RowKeyServicePort;
use super::types::{GroupingBuffers, GroupingPoint, InlineKey, InlineLength, Storage};
use crate::table::types::{CellWord, Half, RowCount, RowNumber};
use core::borrow::Borrow;
use core::cmp::Ordering;
use core::fmt::{Debug, Formatter, Result as FmtResult};
use core::hash::{Hash, Hasher};
use instrumentation::{Instruments, PointName};

impl From<&[CellWord]> for InlineKey {
    fn from(cells: &[CellWord]) -> Self {
        let mut inline = [CellWord::ZERO; INLINE];
        if let Some(prefix) = inline.get_mut(..cells.len())
            && let Ok(length) = u8::try_from(cells.len())
        {
            prefix.copy_from_slice(cells);
            Self(Storage::Inline(InlineLength(length), inline))
        } else {
            Self(Storage::Heap(cells.to_vec()))
        }
    }
}
impl Borrow<[CellWord]> for InlineKey {
    fn borrow(&self) -> &[CellWord] {
        match &self.0 {
            Storage::Inline(len, words) => match words.get(..usize::from(len.0)) {
                Some(slice) => slice,
                None => &[],
            },
            Storage::Heap(words) => words,
        }
    }
}

impl PartialEq for InlineKey {
    fn eq(&self, other: &Self) -> bool {
        <Self as Borrow<[CellWord]>>::borrow(self) == <Self as Borrow<[CellWord]>>::borrow(other)
    }
}

impl Eq for InlineKey {}

impl Hash for InlineKey {
    fn hash<H>(&self, state: &mut H)
    where
        H: Hasher,
    {
        <Self as Borrow<[CellWord]>>::borrow(self).hash(state);
    }
}

impl Debug for InlineLength {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        Debug::fmt(&self.0, f)
    }
}

impl From<GroupingPoint> for PointName {
    fn from(value: GroupingPoint) -> Self {
        let name: &'static str = value.into();
        name.into()
    }
}

/// Whether two rows share identical key cells across all grouping columns.
#[derive(Clone, Copy, PartialEq, Eq)]
enum RowMatch {
    /// Every key column cell matched.
    Same,
    /// At least one key column cell differed.
    Distinct,
}

/// Tracks the immediately preceding kept row during deduplication without bare `Option`.
#[derive(Clone, Copy)]
enum PriorRow {
    /// No row has been kept yet.
    None,
    /// Most recently kept row number.
    Row(RowNumber),
}

/// Group rows by their ordered key cells while preserving the original order of the winners.
#[derive(Clone, Copy, Debug)]
pub(super) struct RowKeyService<I> {
    /// Worker measurements.
    instruments: I,
}
impl<I: Instruments> RowKeyService<I> {
    /// Bind row grouping to the selected worker instrumentation.
    pub(super) fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> RowKeyServicePort for RowKeyService<I> {
    fn first_rows(
        &self,
        columns: impl ExactSizeIterator<Item = impl Iterator<Item = CellWord> + Clone> + Clone,
        rows: RowCount,
        buffers: &mut GroupingBuffers,
    ) -> RowCount {
        buffers.kept.0.clear();
        let row_len = usize::from(rows);
        let col_len = columns.len();
        assert!(
            u32::try_from(row_len).is_ok() && u32::try_from(col_len).is_ok(),
            "key dimensions exceed the address range"
        );
        if row_len <= 1 || col_len == 0 {
            buffers.order.0.clear();
            if row_len > 0 {
                buffers.kept.0.push(RowNumber::from(0));
            }
            return buffers.kept.0.len().into();
        }
        self.instruments
            .measure(GroupingPoint::FirstRows.into(), || {
                let total_cells = col_len.saturating_mul(row_len);
                let mut cells = Vec::with_capacity(total_cells);
                for col in columns {
                    let start = cells.len();
                    cells.extend(col.take(row_len));
                    assert_eq!(
                        cells.len() - start,
                        row_len,
                        "each column must cover the requested rows"
                    );
                }
                buffers.order.0.clear();
                buffers.order.0.extend(
                    (0..row_len).map(|row| RowNumber::from(u32::try_from(row).unwrap_or(u32::MAX))),
                );
                buffers.order.0.sort_unstable_by(|&left_row, &right_row| {
                    compare_rows(&cells, row_len, col_len, left_row, right_row)
                });
                let mut prev = PriorRow::None;

                for &row in &buffers.order.0 {
                    if let PriorRow::Row(prior) = prev
                        && same_key(&cells, row_len, col_len, prior, row) == RowMatch::Same
                    {
                        continue;
                    }
                    buffers.kept.0.push(row);
                    prev = PriorRow::Row(row);
                }

                buffers.kept.0.sort_unstable();
            });
        buffers.kept.0.len().into()
    }
}

/// Compare two rows across all materialized key columns, breaking ties by source row number.
fn compare_rows(
    cells: &[CellWord],
    row_len: usize,
    col_len: usize,
    left_row: RowNumber,
    right_row: RowNumber,
) -> Ordering {
    let left_idx = usize::from(Half::from(u32::from(left_row)));
    let right_idx = usize::from(Half::from(u32::from(right_row)));
    for col in 0..col_len {
        let base = col * row_len;
        let left_word = match cells.get(base + left_idx) {
            Some(&word) => word,
            None => CellWord::ZERO,
        };
        let right_word = match cells.get(base + right_idx) {
            Some(&word) => word,
            None => CellWord::ZERO,
        };
        match left_word.cmp(&right_word) {
            Ordering::Equal => {}
            Ordering::Less => return Ordering::Less,
            Ordering::Greater => return Ordering::Greater,
        }
    }
    left_row.cmp(&right_row)
}

/// Report whether two rows carry identical cells across all materialized key columns.
fn same_key(
    cells: &[CellWord],
    row_len: usize,
    col_len: usize,
    prior: RowNumber,
    row: RowNumber,
) -> RowMatch {
    let prior_idx = usize::from(Half::from(u32::from(prior)));
    let row_idx = usize::from(Half::from(u32::from(row)));
    for col in 0..col_len {
        let base = col * row_len;
        if cells.get(base + prior_idx) != cells.get(base + row_idx) {
            return RowMatch::Distinct;
        }
    }
    RowMatch::Same
}
