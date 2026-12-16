//! Group rows by projected keys, preserving encounter order.
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::run::concepts::row_groups::interface::RowGroupsServicePort;
use crate::run::concepts::row_groups::schema::{
    AggregateCount, Bucket, DistinctRows, DistinctSlot, Group, GroupHash, GroupIndex, Groups,
    Occurrence,
};
use instrumentation::{Instruments, MeasurementCount};
use rustc_hash::FxHasher;
use ryo_table::column_read::interface::ColumnReadServicePort as ColumnRead;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellWord, Count, DirectSlice, RowHit, RowNumber};
use std::hash::Hasher as _;

/// Grouping strategy selected before opening input rows.
#[derive(Clone)]
pub(super) struct RowGroupsService<I> {
    /// Recorder shared with the enclosing worker.
    instruments: I,
}
impl<I: Instruments> RowGroupsService<I> {
    /// Retain the caller's observer.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I: Instruments> ObservationServicePort for RowGroupsService<I> {
    type Kit = I;
    fn operation_observer(&self) -> &I {
        &self.instruments
    }
}
impl<I: Instruments> RowGroupsServicePort for RowGroupsService<I> {
    /// Borrow the accumulator for a previously resolved group.
    ///
    /// # Errors
    /// Returns a fault if the ordinal is outside the current group table.
    fn data<'a, T>(
        &self,
        groups: &'a mut Groups<T>,
        ordinal: GroupIndex,
    ) -> Result<&'a mut T, OperatorFault> {
        groups
            .entries
            .get_mut(ordinal.0)
            .map(|record| &mut record.value)
            .ok_or(OperatorFault::NotRun)
    }
    /// Hash each column exactly once, then compare collisions against the original first rows.
    fn position<T>(
        &self,
        groups: &mut Groups<T>,
        columns: &[impl ColumnRead],
        row: RowNumber,
    ) -> GroupIndex
    where
        T: Default,
    {
        self.position_hashed(groups, columns, row, self.row_hash(columns, row))
    }

    /// Find the first row that agrees on every column, even if two unequal rows have the same full hash.
    fn position_hashed<T>(
        &self,
        groups: &mut Groups<T>,
        columns: &[impl ColumnRead],
        row: RowNumber,
        hash: GroupHash,
    ) -> GroupIndex
    where
        T: Default,
    {
        let entries = &mut groups.entries;
        let entry = groups.buckets.entry(
            hash.0,
            |bucket| {
                bucket.hash == hash
                    && entries.get(bucket.ordinal.0).is_some_and(|record| {
                        columns
                            .iter()
                            .all(|cursor| cursor.at(record.first) == cursor.at(row))
                    })
            },
            |bucket| bucket.hash.0,
        );
        entry
            .or_insert_with(|| {
                let ordinal = GroupIndex(entries.len());
                entries.push(Group {
                    first: row,
                    value: T::default(),
                });
                Bucket { hash, ordinal }
            })
            .get()
            .ordinal
    }

    /// Hash the selected source columns in projection order.
    fn row_hash(&self, columns: &[impl ColumnRead], row: RowNumber) -> GroupHash {
        match columns {
            [c0] => mix_word(c0.at(row)),
            [c0, c1] => hash_pair(c0.at(row), c1.at(row)),
            [c0, c1, c2] => hash_triple(c0.at(row), c1.at(row), c2.at(row)),
            _ => {
                let mut hasher = FxHasher::default();
                for cursor in columns {
                    hasher.write_u64(u64::from(cursor.at(row)));
                }
                GroupHash(hasher.finish())
            }
        }
    }

    /// Test a projected key from another table against the original retained row for each hash.
    fn membership(
        &self,
        keys: &DistinctRows,
        stored: &[impl ColumnRead],
        probe: &[impl ColumnRead],
        row: RowNumber,
    ) -> RowHit {
        if stored.len() != probe.len() || keys.len == 0 || keys.slots.is_empty() {
            return RowHit::Miss;
        }
        let hash = self.row_hash(probe, row);
        let mask = keys.slots.len() - 1;
        let epoch = keys.epoch;
        let mut idx = slot_index(hash, DistinctMask(mask)).0;
        while let Some(slot) = keys.slots.get(idx) {
            if slot.epoch != epoch {
                return RowHit::Miss;
            }
            if slot.hash == hash
                && stored
                    .iter()
                    .zip(probe)
                    .all(|(left, right)| left.at(slot.row) == right.at(row))
            {
                return RowHit::Hit;
            }
            idx = (idx + 1) & mask;
        }
        RowHit::Miss
    }

    /// Keep only the first input row for each projected tuple (bijective 64-bit mixing for 1-column
    /// keys; full cell comparison on hash match for multi-column keys).
    #[inline]
    fn first(
        &self,
        keys: &mut DistinctRows,
        columns: &[impl ColumnRead],
        row: RowNumber,
    ) -> Occurrence {
        match columns {
            [c0] => insert_single_bijective(keys, c0.at(row), row),
            [c0, c1] => {
                if keys.slots.is_empty()
                    || keys.len.saturating_add(1).saturating_mul(4)
                        > keys.slots.len().saturating_mul(3)
                {
                    grow_distinct(keys);
                }
                let (w0, w1) = (c0.at(row), c1.at(row));
                let hash = hash_pair(w0, w1);
                let mask = keys.slots.len() - 1;
                let epoch = keys.epoch;
                let mut idx = slot_index(hash, DistinctMask(mask)).0;
                while let Some(slot) = keys.slots.get_mut(idx) {
                    if slot.epoch != epoch {
                        *slot = DistinctSlot { epoch, row, hash };
                        keys.len += 1;
                        return Occurrence::First;
                    }
                    if slot.hash == hash && c0.at(slot.row) == w0 && c1.at(slot.row) == w1 {
                        return Occurrence::Repeated;
                    }
                    idx = (idx + 1) & mask;
                }
                Occurrence::Repeated
            }
            [c0, c1, c2] => {
                if keys.slots.is_empty()
                    || keys.len.saturating_add(1).saturating_mul(4)
                        > keys.slots.len().saturating_mul(3)
                {
                    grow_distinct(keys);
                }
                let (w0, w1, w2) = (c0.at(row), c1.at(row), c2.at(row));
                let hash = hash_triple(w0, w1, w2);
                let mask = keys.slots.len() - 1;
                let epoch = keys.epoch;
                let mut idx = slot_index(hash, DistinctMask(mask)).0;
                while let Some(slot) = keys.slots.get_mut(idx) {
                    if slot.epoch != epoch {
                        *slot = DistinctSlot { epoch, row, hash };
                        keys.len += 1;
                        return Occurrence::First;
                    }
                    if slot.hash == hash
                        && c0.at(slot.row) == w0
                        && c1.at(slot.row) == w1
                        && c2.at(slot.row) == w2
                    {
                        return Occurrence::Repeated;
                    }
                    idx = (idx + 1) & mask;
                }
                Occurrence::Repeated
            }
            _ => {
                if keys.slots.is_empty()
                    || keys.len.saturating_add(1).saturating_mul(4)
                        > keys.slots.len().saturating_mul(3)
                {
                    grow_distinct(keys);
                }
                let hash = self.row_hash(columns, row);
                let mask = keys.slots.len() - 1;
                let epoch = keys.epoch;
                let mut idx = slot_index(hash, DistinctMask(mask)).0;
                while let Some(slot) = keys.slots.get_mut(idx) {
                    if slot.epoch != epoch {
                        *slot = DistinctSlot { epoch, row, hash };
                        keys.len += 1;
                        return Occurrence::First;
                    }
                    if slot.hash == hash
                        && columns
                            .iter()
                            .all(|column| column.at(row) == column.at(slot.row))
                    {
                        return Occurrence::Repeated;
                    }
                    idx = (idx + 1) & mask;
                }
                Occurrence::Repeated
            }
        }
    }

    /// Keep only the first row across selected output field slices (`active` column indices),
    /// using direct slice access and 1-column bijective hashing without closure overhead.
    #[inline]
    fn first_output_fields<C>(
        &self,
        keys: &mut DistinctRows,
        fields: &[C],
        active: &[ColumnNumber],
        row: RowNumber,
    ) -> Occurrence
    where
        C: AsRef<[CellWord]>,
    {
        let idx_of = |col: ColumnNumber| usize::try_from(u32::from(col)).unwrap_or(usize::MAX);
        match active {
            [c0] => {
                let word = fields
                    .get(idx_of(*c0))
                    .map_or_else(|| u64::MAX.into(), |col| slice_at(col.as_ref(), row));
                insert_single_bijective(keys, word, row)
            }
            [c0, c1] => {
                let (Some(s0), Some(s1)) = (
                    fields.get(idx_of(*c0)).map(AsRef::as_ref),
                    fields.get(idx_of(*c1)).map(AsRef::as_ref),
                ) else {
                    return Occurrence::Repeated;
                };
                if keys.slots.is_empty()
                    || keys.len.saturating_add(1).saturating_mul(4)
                        > keys.slots.len().saturating_mul(3)
                {
                    grow_distinct(keys);
                }
                let (w0, w1) = (slice_at(s0, row), slice_at(s1, row));
                let hash = hash_pair(w0, w1);
                let mask = keys.slots.len() - 1;
                let epoch = keys.epoch;
                let mut idx = slot_index(hash, DistinctMask(mask)).0;
                while let Some(slot) = keys.slots.get_mut(idx) {
                    if slot.epoch != epoch {
                        *slot = DistinctSlot { epoch, row, hash };
                        keys.len += 1;
                        return Occurrence::First;
                    }
                    if slot.hash == hash
                        && slice_at(s0, slot.row) == w0
                        && slice_at(s1, slot.row) == w1
                    {
                        return Occurrence::Repeated;
                    }
                    idx = (idx + 1) & mask;
                }
                Occurrence::Repeated
            }
            [c0, c1, c2] => {
                let (Some(s0), Some(s1), Some(s2)) = (
                    fields.get(idx_of(*c0)).map(AsRef::as_ref),
                    fields.get(idx_of(*c1)).map(AsRef::as_ref),
                    fields.get(idx_of(*c2)).map(AsRef::as_ref),
                ) else {
                    return Occurrence::Repeated;
                };
                if keys.slots.is_empty()
                    || keys.len.saturating_add(1).saturating_mul(4)
                        > keys.slots.len().saturating_mul(3)
                {
                    grow_distinct(keys);
                }
                let (w0, w1, w2) = (slice_at(s0, row), slice_at(s1, row), slice_at(s2, row));
                let hash = hash_triple(w0, w1, w2);
                let mask = keys.slots.len() - 1;
                let epoch = keys.epoch;
                let mut idx = slot_index(hash, DistinctMask(mask)).0;
                while let Some(slot) = keys.slots.get_mut(idx) {
                    if slot.epoch != epoch {
                        *slot = DistinctSlot { epoch, row, hash };
                        keys.len += 1;
                        return Occurrence::First;
                    }
                    if slot.hash == hash
                        && slice_at(s0, slot.row) == w0
                        && slice_at(s1, slot.row) == w1
                        && slice_at(s2, slot.row) == w2
                    {
                        return Occurrence::Repeated;
                    }
                    idx = (idx + 1) & mask;
                }
                Occurrence::Repeated
            }
            _ => first_by_cell(keys, active.len().into(), row, |col, at| {
                active
                    .get(usize::from(col))
                    .and_then(|&field_col| fields.get(idx_of(field_col)))
                    .map_or_else(|| u64::MAX.into(), |column| slice_at(column.as_ref(), at))
            }),
        }
    }

    /// Keep first occurrences in input order. Single-column keys use bijective 64-bit word mixing;
    /// multi-column keys compare all projected columns on equal full hashes.
    fn first_rows<'out>(
        &self,
        keys: &mut DistinctRows,
        columns: &[impl ColumnRead],
        input: impl Iterator<Item = RowNumber>,
        output: &'out mut Vec<RowNumber>,
    ) -> &'out [RowNumber] {
        let kit = self.operation_observer();
        let point = concat!(module_path!(), stringify!(::first_rows)).into();
        let start = kit.enter(point);

        keys.clear();
        output.clear();
        match columns {
            [c0] => {
                if let DirectSlice::Contiguous(s0) = c0.direct_slice() {
                    for row in input {
                        if insert_single_bijective(keys, slice_at(s0, row), row)
                            == Occurrence::First
                        {
                            output.push(row);
                        }
                    }
                } else {
                    for row in input {
                        if insert_single_bijective(keys, c0.at(row), row) == Occurrence::First {
                            output.push(row);
                        }
                    }
                }
            }
            [c0, c1] => {
                if let (DirectSlice::Contiguous(s0), DirectSlice::Contiguous(s1)) =
                    (c0.direct_slice(), c1.direct_slice())
                {
                    for row in input {
                        if keys.slots.is_empty()
                            || keys.len.saturating_add(1).saturating_mul(4)
                                > keys.slots.len().saturating_mul(3)
                        {
                            grow_distinct(keys);
                        }
                        let (w0, w1) = (slice_at(s0, row), slice_at(s1, row));
                        let hash = hash_pair(w0, w1);
                        let mask = keys.slots.len() - 1;
                        let epoch = keys.epoch;
                        let mut idx = slot_index(hash, DistinctMask(mask)).0;
                        while let Some(slot) = keys.slots.get_mut(idx) {
                            if slot.epoch != epoch {
                                *slot = DistinctSlot { epoch, row, hash };
                                keys.len += 1;
                                output.push(row);
                                break;
                            }
                            if slot.hash == hash
                                && slice_at(s0, slot.row) == w0
                                && slice_at(s1, slot.row) == w1
                            {
                                break;
                            }
                            idx = (idx + 1) & mask;
                        }
                    }
                } else {
                    output.extend(
                        input.filter(|&row| self.first(keys, columns, row) == Occurrence::First),
                    );
                }
            }
            _ => {
                output.extend(
                    input.filter(|&row| self.first(keys, columns, row) == Occurrence::First),
                );
            }
        }
        kit.leave(
            start,
            &[MeasurementCount {
                name: crate::run::constants::ROWS_OUT.into(),
                value: u64::try_from(output.len()).unwrap_or(u64::MAX).into(),
            }],
        );
        output
    }
}
/// Counts are number cells. The portable aggregate preserves the signed maximum
/// when a caller's machine-sized count exceeds the representable number.
impl From<AggregateCount> for CellWord {
    fn from(AggregateCount(count): AggregateCount) -> Self {
        i64::try_from(usize::from(count))
            .unwrap_or(i64::MAX)
            .cast_unsigned()
            .into()
    }
}
/// Odd 64-bit multiplicative constant for bijective single-word mixing (`ODD_K_64 & 1 == 1`).
pub(crate) const ODD_K_64: u64 = 0xf135_7aea_2e62_a9c5;

/// Bijective 64-bit single-word mix: `mix_word(a) == mix_word(b)` iff `a == b` on all targets.
#[inline]
fn mix_word(word: CellWord) -> GroupHash {
    GroupHash(u64::from(word).wrapping_mul(ODD_K_64).rotate_left(26))
}

/// Standard two-word `FxHash` without loop overhead.
#[inline]
fn hash_pair(first: CellWord, second: CellWord) -> GroupHash {
    let mut hasher = FxHasher::default();
    hasher.write_u64(u64::from(first));
    hasher.write_u64(u64::from(second));
    GroupHash(hasher.finish())
}

/// Standard three-word `FxHash` without loop overhead.
#[inline]
fn hash_triple(first: CellWord, second: CellWord, third: CellWord) -> GroupHash {
    let mut hasher = FxHasher::default();
    hasher.write_u64(u64::from(first));
    hasher.write_u64(u64::from(second));
    hasher.write_u64(u64::from(third));
    GroupHash(hasher.finish())
}

/// Read a cell word from a direct contiguous slice with absent fallback.
#[inline]
fn slice_at(slice: &[CellWord], row: RowNumber) -> CellWord {
    let idx = usize::try_from(u32::from(row)).unwrap_or(usize::MAX);
    slice.get(idx).copied().unwrap_or_else(|| u64::MAX.into())
}

/// Insert one 1-column row using bijective hash equality (zero random-access prior-row reread).
#[inline]
fn insert_single_bijective(keys: &mut DistinctRows, word: CellWord, row: RowNumber) -> Occurrence {
    if keys.slots.is_empty()
        || keys.len.saturating_add(1).saturating_mul(4) > keys.slots.len().saturating_mul(3)
    {
        grow_distinct(keys);
    }
    let hash = mix_word(word);
    let mask = keys.slots.len() - 1;
    let epoch = keys.epoch;
    let mut idx = slot_index(hash, DistinctMask(mask)).0;
    while let Some(slot) = keys.slots.get_mut(idx) {
        if slot.epoch != epoch {
            *slot = DistinctSlot { epoch, row, hash };
            keys.len += 1;
            return Occurrence::First;
        }
        if slot.hash == hash {
            return Occurrence::Repeated;
        }
        idx = (idx + 1) & mask;
    }
    Occurrence::Repeated
}

/// Initial power-of-two slot count when allocating a `DistinctRows` table.
const INITIAL_DISTINCT_SLOTS: usize = 16;

/// Bitmask for a power-of-two open-addressed distinct-row table.
#[derive(Clone, Copy)]
struct DistinctMask(usize);

/// Slot offset within an open-addressed distinct-row table.
#[derive(Clone, Copy)]
struct DistinctIndex(usize);

/// Mask a 64-bit hash into a power-of-two slot index, folding high bits for low-bit dispersion.
#[inline]
fn slot_index(hash: GroupHash, mask: DistinctMask) -> DistinctIndex {
    let folded = hash.0 ^ (hash.0 >> u32::BITS);
    let mask_u64 = u64::try_from(mask.0).unwrap_or(0);
    DistinctIndex(usize::try_from(folded & mask_u64).unwrap_or(0))
}

/// Grow `keys.slots` to the next power of two and reinsert only entries from the current epoch.
fn grow_distinct(keys: &mut DistinctRows) {
    let next_len = if keys.slots.is_empty() {
        INITIAL_DISTINCT_SLOTS
    } else {
        keys.slots.len().saturating_mul(2)
    };
    let empty = DistinctSlot {
        epoch: 0,
        row: RowNumber::from(0_u32),
        hash: GroupHash(0),
    };
    let mut next = vec![empty; next_len];
    let mask = next_len - 1;
    let epoch = keys.epoch;
    for slot in &keys.slots {
        if slot.epoch != epoch {
            continue;
        }
        let mut idx = slot_index(slot.hash, DistinctMask(mask)).0;
        while let Some(target) = next.get_mut(idx) {
            if target.epoch != epoch {
                *target = *slot;
                break;
            }
            idx = (idx + 1) & mask;
        }
    }
    keys.slots = next;
}

/// Keep only the first row for each cell tuple read via `cell_at(col, row)` over `0..width`.
fn first_by_cell(
    keys: &mut DistinctRows,
    width: Count,
    row: RowNumber,
    cell_at: impl Fn(Count, RowNumber) -> CellWord,
) -> Occurrence {
    let cols = usize::from(width);
    if cols == 1 {
        return insert_single_bijective(keys, cell_at(0.into(), row), row);
    }
    if keys.slots.is_empty()
        || keys.len.saturating_add(1).saturating_mul(4) > keys.slots.len().saturating_mul(3)
    {
        grow_distinct(keys);
    }
    let (w0, w1, w2, hash) = match cols {
        2 => {
            let (k0, k1) = (cell_at(0.into(), row), cell_at(1.into(), row));
            (k0, k1, 0.into(), hash_pair(k0, k1))
        }
        3 => {
            let (k0, k1, k2) = (
                cell_at(0.into(), row),
                cell_at(1.into(), row),
                cell_at(2.into(), row),
            );
            (k0, k1, k2, hash_triple(k0, k1, k2))
        }
        _ => {
            let mut hasher = FxHasher::default();
            for col in 0..cols {
                hasher.write_u64(u64::from(cell_at(col.into(), row)));
            }
            (0.into(), 0.into(), 0.into(), GroupHash(hasher.finish()))
        }
    };
    let mask = keys.slots.len() - 1;
    let epoch = keys.epoch;
    let mut idx = slot_index(hash, DistinctMask(mask)).0;
    while let Some(slot) = keys.slots.get_mut(idx) {
        if slot.epoch != epoch {
            *slot = DistinctSlot { epoch, row, hash };
            keys.len += 1;
            return Occurrence::First;
        }
        if slot.hash == hash {
            let prior = slot.row;
            let same = match cols {
                2 => cell_at(0.into(), prior) == w0 && cell_at(1.into(), prior) == w1,
                3 => {
                    cell_at(0.into(), prior) == w0
                        && cell_at(1.into(), prior) == w1
                        && cell_at(2.into(), prior) == w2
                }
                _ => (0..cols).all(|col| cell_at(col.into(), prior) == cell_at(col.into(), row)),
            };
            if same {
                return Occurrence::Repeated;
            }
        }
        idx = (idx + 1) & mask;
    }
    Occurrence::Repeated
}
