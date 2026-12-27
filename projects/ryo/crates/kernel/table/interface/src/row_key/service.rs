//! Build and borrow row keys for ordered grouping.

use super::constants::INLINE;
use super::interface::RowKeyServicePort;
use super::types::{GroupingPoint, InlineKey, InlineLength, Storage};
use crate::table::types::{CellWord, Half, RowBuffer, RowCount, RowNumber};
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
            Storage::Inline(len, words) => words.get(..usize::from(len.0)).unwrap_or_default(),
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
        order: &mut RowBuffer,
        kept: &mut RowBuffer,
    ) -> RowCount {
        kept.0.clear();
        let row_len = usize::from(rows);
        let col_len = columns.len();
        assert!(
            u32::try_from(row_len).is_ok() && u32::try_from(col_len).is_ok(),
            "key dimensions exceed the address range"
        );
        if row_len <= 1 || col_len == 0 {
            order.0.clear();
            if row_len > 0 {
                kept.0.push(RowNumber::from(0));
            }
            return kept.0.len().into();
        }
        self.instruments
            .measure(GroupingPoint::FirstRows.into(), || {
                order.0.clear();
                order.0.extend(
                    (0..row_len).map(|row| RowNumber::from(u32::try_from(row).unwrap_or(u32::MAX))),
                );
                order.0.sort_unstable_by(|&left_row, &right_row| {
                    compare_rows(&columns, left_row, right_row)
                });
                let mut prev = PriorRow::None;

                for &row in &order.0 {
                    if let PriorRow::Row(prior) = prev
                        && same_key(&columns, prior, row) == RowMatch::Same
                    {
                        continue;
                    }
                    kept.0.push(row);
                    prev = PriorRow::Row(row);
                }

                kept.0.sort_unstable();
            });
        kept.0.len().into()
    }
}

/// Compare two rows across all key columns, breaking ties by source row number.
fn compare_rows<C, W>(columns: &C, left_row: RowNumber, right_row: RowNumber) -> Ordering
where
    C: ExactSizeIterator<Item = W> + Clone,
    W: Iterator<Item = CellWord> + Clone,
{
    for col in columns.clone() {
        match cell_pair(&col, left_row, right_row) {
            Ordering::Equal => {}
            Ordering::Less => return Ordering::Less,
            Ordering::Greater => return Ordering::Greater,
        }
    }
    left_row.cmp(&right_row)
}

/// Report whether two rows carry identical cells across all key columns.
fn same_key<C, W>(columns: &C, prior: RowNumber, row: RowNumber) -> RowMatch
where
    C: ExactSizeIterator<Item = W> + Clone,
    W: Iterator<Item = CellWord> + Clone,
{
    for col in columns.clone() {
        if cell_pair(&col, prior, row) != Ordering::Equal {
            return RowMatch::Distinct;
        }
    }
    RowMatch::Same
}

/// Compare two source rows within one column cursor.
fn cell_pair<W>(col: &W, left_row: RowNumber, right_row: RowNumber) -> Ordering
where
    W: Iterator<Item = CellWord> + Clone,
{
    cell(col.clone(), left_row).cmp(&cell(col.clone(), right_row))
}

/// Read one source row from the column's cursor.
fn cell(mut words: impl Iterator<Item = CellWord>, row: RowNumber) -> CellWord {
    let index = usize::from(Half::from(u32::from(row)));
    let word = words.nth(index);
    assert!(word.is_some(), "each column must cover the requested rows");
    word.unwrap_or(CellWord::ZERO)
}
