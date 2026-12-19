//! Compare borrowed composite key projections using the worker's selected recorder.
use super::interface::CompositeProbeBindingServicePort;
use crate::kernels::concepts::composite_probe::interface::CompositeProbeServicePort;
use crate::operator_catalog::collections::operators::antijoin::types::{
    AntijoinKey, KeyGroup, KeyHash, KeyMatch, LeftKeyEntry, RightKeyEntry,
};
use crate::operator_catalog::concepts::paired_columns::schema::RowNumbers;
use crate::operator_catalog::errors::OperatorFault;
use hashbrown::HashTable;
use instrumentation::Instruments;
use ryo_table::column_read::interface::ColumnReadServicePort as ColumnRead;
use ryo_table::table::types::{CellWord, RowCount, RowHit, RowNumber};

/// Composite-key probing strategy retaining the worker recorder or borrowed key projections.
#[derive(Clone, Copy)]
pub(super) struct CompositeProbeBindingService<State>(State);

impl<I: Instruments> CompositeProbeBindingService<I> {
    /// Retain the worker recorder across composite-key probes.
    pub(super) const fn new(instruments: I) -> Self {
        Self(instruments)
    }
}

impl<I: Instruments> CompositeProbeBindingServicePort for CompositeProbeBindingService<I> {
    #[inline]
    fn word_match(&self, left: CellWord, right: CellWord) -> RowHit {
        if left == right {
            RowHit::Hit
        } else {
            RowHit::Miss
        }
    }

    type Reader<'a, L, R>
        = CompositeProbeBindingService<(&'a Self, &'a [L], &'a [R])>
    where
        Self: 'a,
        L: ColumnRead + 'a,
        R: ColumnRead + 'a;
}

impl<'a, P, L, R> From<(&'a P, &'a [L], &'a [R])>
    for CompositeProbeBindingService<(&'a P, &'a [L], &'a [R])>
{
    fn from(keys: (&'a P, &'a [L], &'a [R])) -> Self {
        Self(keys)
    }
}

impl<I: Instruments, L: ColumnRead, R: ColumnRead> CompositeProbeServicePort
    for CompositeProbeBindingService<(&CompositeProbeBindingService<I>, &[L], &[R])>
{
    #[inline]
    fn key_match(&self, left_row: RowNumber, right_row: RowNumber) -> RowHit {
        let Self((policy, left, right)) = *self;
        let matches =
            |lhs: CellWord, rhs: CellWord| lhs == rhs && policy.word_match(lhs, rhs) == RowHit::Hit;
        let equal = match (left, right) {
            ([l0, l1], [r0, r1]) => {
                matches(l0.at(left_row), r0.at(right_row))
                    && matches(l1.at(left_row), r1.at(right_row))
            }
            ([l0, l1, l2], [r0, r1, r2]) => {
                matches(l0.at(left_row), r0.at(right_row))
                    && matches(l1.at(left_row), r1.at(right_row))
                    && matches(l2.at(left_row), r2.at(right_row))
            }
            _ => {
                left.len() == right.len()
                    && left.iter().zip(right).all(|(left_col, right_col)| {
                        matches(left_col.at(left_row), right_col.at(right_row))
                    })
            }
        };
        if equal { RowHit::Hit } else { RowHit::Miss }
    }

    fn unmatched_against_right(
        self,
        left: RowCount,
        right: RowCount,
        start_row: RowNumber,
    ) -> Result<impl Iterator<Item = RowNumber>, OperatorFault> {
        let Self((policy, lhs, rhs)) = self;
        policy.0.measure_result(
            concat!(module_path!(), stringify!(::unmatched_against_right)).into(),
            || {
                let left = RowNumbers::try_from(left)?;
                let right = RowNumbers::try_from(right)?;
                let start_idx = usize::try_from(u32::from(start_row)).unwrap_or(left.len());
                let right_keys = CompositeProbeBindingService::from((policy, rhs, rhs));
                let mut table: HashTable<RightKeyEntry> = HashTable::with_capacity(right.len());
                for row in right {
                    let hash = KeyHash::from(AntijoinKey(rhs, row));
                    let _entry = table
                        .entry(
                            hash.0,
                            |entry| {
                                entry.hash == hash
                                    && right_keys.key_match(entry.row, row) == RowHit::Hit
                            },
                            |entry| entry.hash.0,
                        )
                        .or_insert(RightKeyEntry { hash, row });
                }
                Ok(left.skip(start_idx).filter(move |&row| {
                    let hash = KeyHash::from(AntijoinKey(lhs, row));
                    table
                        .find(hash.0, |entry| {
                            entry.hash == hash && self.key_match(row, entry.row) == RowHit::Hit
                        })
                        .is_none()
                }))
            },
        )
    }

    fn unmatched_left_groups(
        self,
        left: RowCount,
        right: RowCount,
        start_row: RowNumber,
    ) -> Result<impl Iterator<Item = RowNumber>, OperatorFault> {
        let Self((policy, lhs, rhs)) = self;
        policy.0.measure_result(
            concat!(module_path!(), stringify!(::unmatched_left_groups)).into(),
            || {
                let left = RowNumbers::try_from(left)?;
                let right = RowNumbers::try_from(right)?;
                let start_idx = usize::try_from(u32::from(start_row)).unwrap_or(usize::MAX);
                let suffix = left.skip(start_idx);
                let remaining_left = suffix.len();
                let left_keys = CompositeProbeBindingService::from((policy, lhs, lhs));
                let mut table: HashTable<LeftKeyEntry> = HashTable::with_capacity(remaining_left);
                let mut row_groups: Vec<KeyGroup> = Vec::with_capacity(remaining_left);
                let mut distinct_count = 0_u32;
                for row in suffix {
                    let hash = KeyHash::from(AntijoinKey(lhs, row));
                    let entry = table
                        .entry(
                            hash.0,
                            |existing| {
                                existing.hash == hash
                                    && left_keys.key_match(existing.row, row) == RowHit::Hit
                            },
                            |existing| existing.hash.0,
                        )
                        .or_insert_with(|| {
                            let group = KeyGroup(distinct_count);
                            distinct_count = distinct_count.saturating_add(1);
                            LeftKeyEntry { hash, row, group }
                        });
                    row_groups.push(entry.get().group);
                }
                let group_total = usize::try_from(distinct_count)
                    .map_err(|_overflow| OperatorFault::ShapeMismatch)?;
                let mut matched = vec![KeyMatch::Unmatched; group_total];
                let mut remaining = group_total;
                for row in right {
                    let hash = KeyHash::from(AntijoinKey(rhs, row));
                    if let Some(entry) = table.find(hash.0, |existing| {
                        existing.hash == hash && self.key_match(existing.row, row) == RowHit::Hit
                    }) && let Some(slot) =
                        matched.get_mut(usize::try_from(entry.group.0).unwrap_or(usize::MAX))
                        && *slot == KeyMatch::Unmatched
                    {
                        *slot = KeyMatch::Matched;
                        remaining = remaining.saturating_sub(1);
                        if remaining == 0 {
                            break;
                        }
                    }
                }
                if remaining == 0 {
                    row_groups.clear();
                }
                Ok((u32::from(start_row)..=u32::MAX)
                    .map(RowNumber::from)
                    .zip(row_groups)
                    .filter_map(move |(number, group)| {
                        usize::try_from(group.0)
                            .is_ok_and(|index| matched.get(index) == Some(&KeyMatch::Unmatched))
                            .then_some(number)
                    }))
            },
        )
    }
}
