//! Retain and borrow the native path supplied to a capture.

/// Retain the caller's path allocation across capture operations.
///
/// Consumers borrow native bytes from the handle. Its shared allocation stays opaque.
///
/// ```compile_fail,E0277
/// use std::{path::Path, sync::Arc};
/// let original = Arc::<Path>::from(Path::new("source"));
/// let captured = ryo_operators::capture_path(original);
/// let _: Arc<Path> = captured.into();
/// ```
///
/// The handle exposes its bytes through the capture service.
///
/// ```compile_fail,E0277
/// use std::{ops::Deref, path::Path, sync::Arc};
/// fn pointer<T: Deref<Target = Arc<Path>>>() {}
/// pointer::<ryo_operators::CapturePath>();
/// ```
///
/// ```compile_fail,E0277
/// use std::{path::Path, sync::Arc};
/// fn shared<T: AsRef<Arc<Path>>>() {}
/// shared::<ryo_operators::CapturePath>();
/// ```
#[must_use = "the returned path owns the storage used by future captures"]
pub fn capture_path(path: ::std::sync::Arc<::std::path::Path>) -> super::types::CapturePath {
    super::types::CapturePath::from(super::types::PathStorage(path))
}
/// Borrow the native encoded path spelling without making a second path buffer.
#[must_use = "the borrowed bytes are the path representation"]
pub fn bytes(path: &super::types::CapturePath) -> ryo_symbols::lookup::types::TextBytes<'_> {
    path.as_ref().0.as_os_str().as_encoded_bytes().into()
}

use crate::operator_catalog::errors::OperatorFault;
use crate::run::concepts::row_groups::schema::{
    Bucket, DistinctRows, DistinctSlot, Group, GroupHash, GroupIndex, Groups, Occurrence,
};
use ryo_table::{
    column_read::interface::ColumnReadServicePort as ColumnRead,
    table::types::{RowCount, RowNumber},
};
use std::hash::Hasher as _;

/// Hash each column exactly once, then compare collisions against the original first rows.
pub(crate) fn position<T>(
    groups: &mut Groups<T>,
    columns: &[impl ColumnRead],
    row: RowNumber,
) -> GroupIndex
where
    T: Default,
{
    position_hashed(groups, columns, row, row_hash(columns, row))
}

/// Find the first row that agrees on every column, even if two unequal rows have the same full hash.
pub(crate) fn position_hashed<T>(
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

/// Access one group by its already-resolved ordinal.
pub(crate) fn data<T>(
    groups: &mut Groups<T>,
    ordinal: GroupIndex,
) -> Result<&mut T, OperatorFault> {
    let Some(record) = groups.entries.get_mut(ordinal.0) else {
        return Err(OperatorFault::NotRun);
    };
    Ok(&mut record.value)
}

/// Visit each accumulator once, without probing the keys again.
pub(crate) fn ordered<T>(groups: Groups<T>) -> impl Iterator<Item = Group<T>> {
    groups.entries.into_iter()
}

/// Counts are number cells. The portable aggregate preserves the signed maximum
/// when a caller's machine-sized count exceeds the representable number.
pub(crate) fn count_word(count: RowCount) -> ryo_table::table::types::CellWord {
    i64::try_from(usize::from(count))
        .unwrap_or(i64::MAX)
        .cast_unsigned()
        .into()
}

/// Odd 64-bit multiplicative constant for bijective single-word mixing (`ODD_K_64 & 1 == 1`).
pub(crate) const ODD_K_64: u64 = 0xf135_7aea_2e62_a9c5;

/// Bijective 64-bit single-word mix: `mix_word(a) == mix_word(b)` iff `a == b` on all targets.
#[inline]
fn mix_word(word: ryo_table::table::types::CellWord) -> GroupHash {
    GroupHash(u64::from(word).wrapping_mul(ODD_K_64).rotate_left(26))
}

/// Standard two-word `FxHash` without loop overhead.
#[inline]
fn hash_pair(
    first: ryo_table::table::types::CellWord,
    second: ryo_table::table::types::CellWord,
) -> GroupHash {
    let mut hasher = rustc_hash::FxHasher::default();
    hasher.write_u64(u64::from(first));
    hasher.write_u64(u64::from(second));
    GroupHash(hasher.finish())
}

/// Standard three-word `FxHash` without loop overhead.
#[inline]
fn hash_triple(
    first: ryo_table::table::types::CellWord,
    second: ryo_table::table::types::CellWord,
    third: ryo_table::table::types::CellWord,
) -> GroupHash {
    let mut hasher = rustc_hash::FxHasher::default();
    hasher.write_u64(u64::from(first));
    hasher.write_u64(u64::from(second));
    hasher.write_u64(u64::from(third));
    GroupHash(hasher.finish())
}

/// Hash the selected source columns in projection order.
pub(crate) fn row_hash(columns: &[impl ColumnRead], row: RowNumber) -> GroupHash {
    match columns {
        [c0] => mix_word(c0.at(row)),
        [c0, c1] => hash_pair(c0.at(row), c1.at(row)),
        [c0, c1, c2] => hash_triple(c0.at(row), c1.at(row), c2.at(row)),
        _ => {
            let mut hasher = rustc_hash::FxHasher::default();
            for cursor in columns {
                hasher.write_u64(u64::from(cursor.at(row)));
            }
            GroupHash(hasher.finish())
        }
    }
}

/// Read a cell word from a direct contiguous slice with absent fallback.
#[inline]
fn slice_at(
    slice: &[ryo_table::table::types::CellWord],
    row: RowNumber,
) -> ryo_table::table::types::CellWord {
    let idx = usize::try_from(u32::from(row)).unwrap_or(usize::MAX);
    slice.get(idx).copied().unwrap_or_else(|| u64::MAX.into())
}

/// Insert one 1-column row using bijective hash equality (zero random-access prior-row reread).
#[inline]
fn insert_single_bijective(
    keys: &mut DistinctRows,
    word: ryo_table::table::types::CellWord,
    row: RowNumber,
) -> Occurrence {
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

impl<Owner: crate::operator_catalog::concepts::observation::interface::ObservationServicePort>
    crate::run::concepts::row_groups::interface::RowGroupsServicePort for Owner
{
    /// Keep first occurrences in input order. Single-column keys use bijective 64-bit word mixing;
    /// multi-column keys compare all projected columns on equal full hashes.
    fn first_rows(
        &self,
        keys: &mut DistinctRows,
        columns: &[impl ColumnRead],
        input: impl Iterator<Item = RowNumber>,
        output: &mut Vec<RowNumber>,
    ) {
        use instrumentation::Instruments as _;
        let kit = self.operation_observer();
        let point = concat!(module_path!(), stringify!(::first_rows)).into();
        let start = kit.enter(point);

        clear(keys);
        output.clear();
        match columns {
            [c0] => {
                if let ryo_table::table::types::DirectSlice::Contiguous(s0) = c0.direct_slice() {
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
                if let (
                    ryo_table::table::types::DirectSlice::Contiguous(s0),
                    ryo_table::table::types::DirectSlice::Contiguous(s1),
                ) = (c0.direct_slice(), c1.direct_slice())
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
                        input.filter(|&row| first(keys, columns, row) == Occurrence::First),
                    );
                }
            }
            _ => {
                output.extend(input.filter(|&row| first(keys, columns, row) == Occurrence::First));
            }
        }
        kit.leave(
            start,
            &[instrumentation::MeasurementCount {
                name: crate::run::constants::ROWS_OUT.into(),
                value: u64::try_from(output.len()).unwrap_or(u64::MAX).into(),
            }],
        );
    }
}

/// Maximum distinct-row slot capacity retained between calls (16384 × 16B = 256 KiB).
const MAX_RETAINED_DISTINCT_SLOTS: usize = 16_384;

/// Initial power-of-two slot count when allocating a `DistinctRows` table.
const INITIAL_DISTINCT_SLOTS: usize = 16;

/// Start a new projection within the worker's retained table capacity without memsetting slots.
pub(crate) fn clear(keys: &mut DistinctRows) {
    if keys.len == 0 {
        return;
    }
    keys.len = 0;
    if keys.slots.len() > MAX_RETAINED_DISTINCT_SLOTS {
        keys.slots = Vec::new();
        keys.epoch = 1;
        return;
    }
    keys.epoch = keys.epoch.wrapping_add(1);
    if keys.epoch == 0 {
        for slot in &mut keys.slots {
            slot.epoch = 0;
        }
        keys.epoch = 1;
    }
}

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

/// Test a projected key from another table against the original retained row for each hash.
pub(crate) fn membership(
    keys: &DistinctRows,
    stored: &[impl ColumnRead],
    probe: &[impl ColumnRead],
    row: RowNumber,
) -> ryo_table::table::types::RowHit {
    if stored.len() != probe.len() || keys.len == 0 || keys.slots.is_empty() {
        return ryo_table::table::types::RowHit::Miss;
    }
    let hash = row_hash(probe, row);
    let mask = keys.slots.len() - 1;
    let epoch = keys.epoch;
    let mut idx = slot_index(hash, DistinctMask(mask)).0;
    while let Some(slot) = keys.slots.get(idx) {
        if slot.epoch != epoch {
            return ryo_table::table::types::RowHit::Miss;
        }
        if slot.hash == hash
            && stored
                .iter()
                .zip(probe)
                .all(|(left, right)| left.at(slot.row) == right.at(row))
        {
            return ryo_table::table::types::RowHit::Hit;
        }
        idx = (idx + 1) & mask;
    }
    ryo_table::table::types::RowHit::Miss
}

/// Keep only the first input row for each projected tuple (bijective 64-bit mixing for 1-column
/// keys; full cell comparison on hash match for multi-column keys).
#[inline]
pub(crate) fn first(
    keys: &mut DistinctRows,
    columns: &[impl ColumnRead],
    row: RowNumber,
) -> Occurrence {
    match columns {
        [c0] => insert_single_bijective(keys, c0.at(row), row),
        [c0, c1] => {
            if keys.slots.is_empty()
                || keys.len.saturating_add(1).saturating_mul(4) > keys.slots.len().saturating_mul(3)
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
                || keys.len.saturating_add(1).saturating_mul(4) > keys.slots.len().saturating_mul(3)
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
                || keys.len.saturating_add(1).saturating_mul(4) > keys.slots.len().saturating_mul(3)
            {
                grow_distinct(keys);
            }
            let hash = row_hash(columns, row);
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
pub(crate) fn first_output_fields<C>(
    keys: &mut DistinctRows,
    fields: &[C],
    active: &[ryo_table::table::schema::ColumnNumber],
    row: RowNumber,
) -> Occurrence
where
    C: AsRef<[ryo_table::table::types::CellWord]>,
{
    let idx_of = |col: ryo_table::table::schema::ColumnNumber| {
        usize::try_from(u32::from(col)).unwrap_or(usize::MAX)
    };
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
                || keys.len.saturating_add(1).saturating_mul(4) > keys.slots.len().saturating_mul(3)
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
                if slot.hash == hash && slice_at(s0, slot.row) == w0 && slice_at(s1, slot.row) == w1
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
                || keys.len.saturating_add(1).saturating_mul(4) > keys.slots.len().saturating_mul(3)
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

/// Keep only the first row for each cell tuple read via `cell_at(col, row)` over `0..width`.
pub(crate) fn first_by_cell(
    keys: &mut DistinctRows,
    width: ryo_table::table::types::Count,
    row: RowNumber,
    cell_at: impl Fn(ryo_table::table::types::Count, RowNumber) -> ryo_table::table::types::CellWord,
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
            let mut hasher = rustc_hash::FxHasher::default();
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

/// Publish a group's first key row and its computed number fields in the aggregate's declared order.
pub(crate) fn write_numbers(
    source: &impl ryo_table::stored_read::interface::StoredReadServicePort,
    first: RowNumber,
    keys: &[ryo_table::table::schema::ColumnNumber],
    cursors: &[impl ColumnRead],
    numbers: &[ryo_table::table::types::CellWord],
    writer: &mut impl crate::operator_catalog::concepts::columns::interface::RowWriteServicePort,
) {
    let index = |column: ryo_table::table::schema::ColumnNumber| {
        usize::try_from(u32::from(column)).unwrap_or(usize::MAX)
    };
    crate::operator_catalog::concepts::columns::service::append_row(
        writer,
        (keys.len() + numbers.len()).into(),
        |field| {
            keys.get(index(field))
                .map_or(ryo_table::table::types::CellKind::Number, |&column| {
                    source.kind(column)
                })
        },
        |field| {
            let at = index(field);
            match cursors.get(at) {
                Some(column) => column.at(first),
                None => *core::ops::Index::index(numbers, at - keys.len()),
            }
        },
    );
}

/// Shrink `vec` back to `cap` (clearing first) only when its capacity exceeds `cap`.
#[inline]
fn shrink_vec<T>(vec: &mut Vec<T>, cap: ryo_table::table::types::Count) {
    let limit = usize::from(cap);
    if vec.capacity() > limit {
        vec.clear();
        vec.shrink_to(limit);
    }
}

/// Shrink oversized graph scratch buffers back to soft caps at file boundaries.
pub(crate) fn shrink_graph_scratch(graph: &mut crate::kernels::schema::GraphScratch) {
    use crate::run::constants::{SOFT_CAP_GRAPH, SOFT_CAP_GRAPH_ADJ, SOFT_CAP_GRAPH_EDGES};

    let edge_cap = ryo_table::table::types::Count::from(SOFT_CAP_GRAPH_EDGES);
    let graph_cap = ryo_table::table::types::Count::from(SOFT_CAP_GRAPH);
    let adj_cap = ryo_table::table::types::Count::from(SOFT_CAP_GRAPH_ADJ);

    if graph.edges.groups.groups.capacity() > SOFT_CAP_GRAPH_EDGES {
        graph.edges.groups.groups.clear();
        graph
            .edges
            .groups
            .groups
            .shrink_to(SOFT_CAP_GRAPH_EDGES, |entry| entry.hash.0);
    }
    if graph.edges.starts.capacity() > SOFT_CAP_GRAPH_EDGES {
        graph.edges.starts.clear();
        graph.edges.starts.shrink_to(SOFT_CAP_GRAPH_EDGES);
    }
    shrink_vec(&mut graph.edges.start_order, edge_cap);
    if graph.edges.outgoing.capacity() > SOFT_CAP_GRAPH_EDGES {
        graph.edges.outgoing.clear();
        graph.edges.outgoing.shrink_to(SOFT_CAP_GRAPH_EDGES);
    } else {
        for list in &mut graph.edges.outgoing {
            shrink_vec(list, adj_cap);
        }
    }
    if graph.edges.fixed.capacity() > SOFT_CAP_GRAPH_EDGES {
        graph.edges.fixed.clear();
        graph.edges.fixed.shrink_to(SOFT_CAP_GRAPH_EDGES);
    }
    shrink_vec(&mut graph.walk.stack, graph_cap);
    if graph.walk.visited.capacity() > SOFT_CAP_GRAPH {
        graph.walk.visited.clear();
        graph.walk.visited.shrink_to(SOFT_CAP_GRAPH);
    }
    shrink_vec(&mut graph.walk.touched, graph_cap);
    shrink_vec(&mut graph.walk.found, graph_cap);
    if graph.runs.capacity() > SOFT_CAP_GRAPH {
        graph.runs.clear();
        graph.runs.shrink_to(SOFT_CAP_GRAPH);
    }
    shrink_vec(&mut graph.reached_rows, graph_cap);

    let comp = &mut graph.components;
    if comp.slots.capacity() > SOFT_CAP_GRAPH {
        comp.slots.clear();
        comp.slots.shrink_to(SOFT_CAP_GRAPH);
    }
    shrink_vec(&mut comp.nodes, graph_cap);
    if comp.forward.capacity() > SOFT_CAP_GRAPH {
        comp.forward.clear();
        comp.forward.shrink_to(SOFT_CAP_GRAPH);
    } else {
        for list in &mut comp.forward {
            shrink_vec(list, adj_cap);
        }
    }
    if comp.reverse.capacity() > SOFT_CAP_GRAPH {
        comp.reverse.clear();
        comp.reverse.shrink_to(SOFT_CAP_GRAPH);
    } else {
        for list in &mut comp.reverse {
            shrink_vec(list, adj_cap);
        }
    }
    shrink_vec(&mut comp.visited, graph_cap);
    shrink_vec(&mut comp.cyclic, graph_cap);
    shrink_vec(&mut comp.finish, graph_cap);
    shrink_vec(&mut comp.walk, graph_cap);
    shrink_vec(&mut comp.pending, graph_cap);
    shrink_vec(&mut comp.members, graph_cap);
}
