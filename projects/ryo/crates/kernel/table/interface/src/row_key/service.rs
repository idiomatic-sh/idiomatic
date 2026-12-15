//! Build and borrow row keys for ordered grouping.

use super::constants::INLINE;
use super::types::{InlineKey, InlineLength, Storage};
use crate::table::types::CellWord;
use core::{
    borrow::Borrow,
    hash::{Hash, Hasher},
};

impl From<&[CellWord]> for InlineKey {
    fn from(cells: &[CellWord]) -> Self {
        let mut inline = [CellWord::default(); INLINE];
        if let Some(prefix) = inline.get_mut(..cells.len())
            && let Ok(length) = u8::try_from(cells.len())
        {
            prefix.copy_from_slice(cells);
            InlineKey::from(Storage::Inline(InlineLength(length), inline))
        } else {
            InlineKey::from(Storage::Heap(cells.to_vec()))
        }
    }
}
impl Borrow<[CellWord]> for InlineKey {
    fn borrow(&self) -> &[CellWord] {
        match self.as_ref() {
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

impl core::fmt::Debug for InlineLength {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        core::fmt::Debug::fmt(&self.0, f)
    }
}

use crate::table::types::{RowCount, RowNumber};
use core::cmp::Ordering;
impl From<super::types::GroupingPoint> for instrumentation::PointName {
    fn from(value: super::types::GroupingPoint) -> Self {
        Self::from(<&'static str>::from(value))
    }
}

/// Group rows by their ordered key cells while preserving the original order of the winners.
#[derive(Clone, Copy, Debug)]
pub(super) struct RowKeyService<I> {
    /// Worker measurements.
    instruments: I,
}
impl<I: instrumentation::Instruments> RowKeyService<I> {
    /// Bind row grouping to the selected worker instrumentation.
    pub(super) fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
use super::interface::RowKeyServicePort;
impl<I: instrumentation::Instruments> RowKeyServicePort for RowKeyService<I> {
    fn first_rows(
        &self,
        columns: impl ExactSizeIterator<Item = impl Iterator<Item = CellWord> + Clone> + Clone,
        rows: RowCount,
        order: &mut Vec<RowNumber>,
        kept: &mut Vec<RowNumber>,
    ) -> RowCount {
        kept.clear();
        let row_len = usize::from(rows);
        let col_len = columns.len();
        assert!(
            u32::try_from(row_len).is_ok() && u32::try_from(col_len).is_ok(),
            "key dimensions exceed the address range"
        );
        if row_len <= 1 || col_len == 0 {
            order.clear();
            if row_len > 0 {
                kept.push(RowNumber::from(0));
            }
            return kept.len().into();
        }
        self.instruments
            .measure(super::types::GroupingPoint::FirstRows.into(), || {
                order.clear();
                order.extend(
                    (0..row_len).map(|row| RowNumber::from(u32::try_from(row).unwrap_or(u32::MAX))),
                );
                order.sort_unstable_by(|&left_row, &right_row| {
                    for col in columns.clone() {
                        match cell(col.clone(), left_row).cmp(&cell(col, right_row)) {
                            Ordering::Equal => {}
                            Ordering::Less => return Ordering::Less,
                            Ordering::Greater => return Ordering::Greater,
                        }
                    }
                    left_row.cmp(&right_row)
                });
                let mut prev: Option<RowNumber> = None;

                for &row in order.iter() {
                    let same = prev.is_some_and(|prior| {
                        columns
                            .clone()
                            .all(|col| cell(col.clone(), prior) == cell(col, row))
                    });
                    if !same {
                        kept.push(row);
                        prev = Some(row);
                    }
                }

                kept.sort_unstable();
            });
        kept.len().into()
    }
}

/// Read one source row from the column's cursor.
fn cell(mut words: impl Iterator<Item = CellWord>, row: RowNumber) -> Option<CellWord> {
    let index = usize::from(crate::table::types::Half::from(u32::from(row)));
    let word = words.nth(index);
    assert!(word.is_some(), "each column must cover the requested rows");
    word
}
