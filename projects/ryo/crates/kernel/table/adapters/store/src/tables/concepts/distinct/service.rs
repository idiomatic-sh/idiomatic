//! `DistinctService` for `WorkerTablesServicePort::distinct`, `WorkerTablesServicePort::each_key`, and `DistinctKeys` iteration.
use super::interface::DistinctServicePort;
use super::types::{DistinctKeys, DistinctKeysStorage, SharedKeyVec};
use crate::tables::concepts::packed_population::interface::PackedPopulationServicePort as _;
use crate::tables::concepts::packed_words::types::{PackedPrefix, Words};
use crate::tables::concepts::worker_column::types::NodeWord;
use crate::tables::concepts::worker_room::interface::WorkerRoomServicePort as _;
use crate::tables::concepts::worker_table::interface::WorkerTableServicePort;
use crate::tables::concepts::worker_table::types::TableView;
use crate::tables::concepts::worker_table::types::{FilledInner, TableStorage};
use crate::tables::constants::NULL_WORD;
use crate::tables::types::StorePoint;
use instrumentation::Instruments;
use rustc_hash::FxHashSet;
use ryo_table::column_pool::interface::ColumnPoolServicePort as _;
use ryo_table::row_key::interface::RowKeyServicePort;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, CellWord, Count, RowCount, RowNumber};
use std::rc::Rc;

impl DistinctKeys {
    /// Creates a `DistinctKeys` cursor positioned at the beginning of `storage`.
    #[must_use = "discarding the key iterator drops the computed keys"]
    pub(crate) fn from_storage(storage: DistinctKeysStorage) -> Self {
        Self {
            storage,
            position: Count::from(0),
        }
    }

    /// Borrows the backing storage of this iterator.
    #[must_use = "discarding storage reference drops key lookup"]
    fn storage(&self) -> &DistinctKeysStorage {
        &self.storage
    }

    /// Returns the current zero-based cursor position.
    #[must_use = "discarding cursor drops iterator index"]
    fn cursor(&self) -> Count {
        self.position
    }

    /// Advances the cursor by one key.
    fn advance(&mut self) {
        let next = Count::from(usize::from(self.position).saturating_add(1));
        self.position = next;
    }
}

/// Group rows by their cell values and retain first occurrences.
pub(super) struct DistinctService<C, G, I>
where
    C: WorkerTableServicePort<Kit = I>,
    I: Instruments,
    G: RowKeyServicePort,
{
    /// Injected context.
    context: Rc<C>,
    /// Injected grouping.
    grouping: G,
    /// Injected instruments.
    instruments: I,
}
impl<C, G, I> DistinctService<C, G, I>
where
    C: WorkerTableServicePort<Kit = I>,
    I: Instruments,
    G: RowKeyServicePort,
{
    /// Retain this worker's configured inputs.
    pub(super) fn new(context: Rc<C>, grouping: G, instruments: I) -> Self {
        Self {
            context,
            grouping,
            instruments,
        }
    }
    /// Deduplicates rows of `storage` in input order, reusing the worker room's distinct scratch without cloning.
    /// Returns `None` (zero heap allocations) when every row is already distinct.
    #[must_use = "discarding the deduplicated table drops its pooled columns"]
    fn deduplicate_storage(&self, storage: &TableStorage) -> Option<C::Table> {
        match storage {
            TableStorage::Owned(owned) => self.distinct_columns(
                &owned.shape,
                Count::from(owned.columns.len()),
                owned.rows,
                RowsView::Plain(&owned.columns),
            ),
            TableStorage::Filled(filled) => self.distinct_columns(
                &filled.shape,
                Count::from(filled.columns.len()),
                filled.rows,
                RowsView::Filled(filled),
            ),
            TableStorage::Population(pop) => {
                if usize::from(pop.rows) <= 1 {
                    return None;
                }
                let full = self.context.population().materialize(pop);
                self.distinct_columns(
                    &pop.shape,
                    Count::from(full.columns.len()),
                    full.rows,
                    RowsView::Plain(&full.columns),
                )
            }
        }
    }

    /// Returns `Some(deduped)` when duplicates exist, or `None` when every row is already distinct.
    fn distinct_columns(
        &self,
        shape: &Shape,
        width: Count,
        rows: RowCount,
        view: RowsView<'_>,
    ) -> Option<C::Table> {
        if usize::from(rows) <= 1 {
            return None;
        }
        let kept = self.compute_distinct_rows(width, rows, view);
        let output = if kept.len() == usize::from(rows) {
            None
        } else {
            Some(self.build_distinct_output(shape, width, &kept, view))
        };
        let max_cap = usize::from(self.context.rooms().budgets().distinct_scratch_cap);
        let mut scratch = self.context.rooms().borrow_distinct();
        if kept.capacity() <= max_cap {
            let mut returned = kept;
            returned.clear();
            scratch.kept = returned;
        }
        if scratch.order.capacity() > max_cap {
            scratch.order = Vec::new();
        }
        if scratch.seen.capacity() > max_cap {
            scratch.seen = FxHashSet::default();
        }
        if scratch.seen_pair.capacity() > max_cap {
            scratch.seen_pair = FxHashSet::default();
        }
        if scratch.seen_triple.capacity() > max_cap {
            scratch.seen_triple = FxHashSet::default();
        }
        output
    }

    /// Computes distinct row ordinals in original source order by moving `room.distinct.kept` without cloning.
    fn compute_distinct_rows(
        &self,
        width: Count,
        rows: RowCount,
        view: RowsView<'_>,
    ) -> Vec<RowNumber> {
        let col_len = usize::from(width);
        let row_len = usize::from(rows);
        let mut scratch = self.context.rooms().borrow_distinct();
        scratch.kept.clear();
        if col_len == 0 {
            if row_len > 0 {
                scratch.kept.push(RowNumber::from(0));
            }
            return core::mem::take(&mut scratch.kept);
        }
        if col_len == 1 {
            scratch.seen.clear();
            for row in 0..row_len {
                let row_num = RowNumber::from(u32::try_from(row).unwrap_or(u32::MAX));
                if scratch
                    .seen
                    .insert(view.cell(ColumnNumber::from(0), row_num))
                {
                    scratch.kept.push(row_num);
                }
            }
            return core::mem::take(&mut scratch.kept);
        }
        if col_len == 2 {
            scratch.seen_pair.clear();
            for row in 0..row_len {
                let row_num = RowNumber::from(u32::try_from(row).unwrap_or(u32::MAX));
                let pair = (
                    view.cell(ColumnNumber::from(0), row_num),
                    view.cell(ColumnNumber::from(1), row_num),
                );
                if scratch.seen_pair.insert(pair) {
                    scratch.kept.push(row_num);
                }
            }
            return core::mem::take(&mut scratch.kept);
        }
        if col_len == 3 {
            scratch.seen_triple.clear();
            for row in 0..row_len {
                let row_num = RowNumber::from(u32::try_from(row).unwrap_or(u32::MAX));
                let triple = (
                    view.cell(ColumnNumber::from(0), row_num),
                    view.cell(ColumnNumber::from(1), row_num),
                    view.cell(ColumnNumber::from(2), row_num),
                );
                if scratch.seen_triple.insert(triple) {
                    scratch.kept.push(row_num);
                }
            }
            return core::mem::take(&mut scratch.kept);
        }
        let scratch = &mut *scratch;
        let cells = (0..col_len).map(|i| ColumnWords {
            view,
            column: ColumnNumber::from(u32::try_from(i).unwrap_or(u32::MAX)),
            position: RowCount::from(0),
            rows,
        });
        let kept = self
            .grouping
            .first_rows(cells, rows, &mut scratch.order, &mut scratch.kept);
        debug_assert_eq!(
            usize::from(kept),
            scratch.kept.len(),
            "group count agrees with retained rows"
        );
        core::mem::take(&mut scratch.kept)
    }

    /// Copies the kept distinct row ordinals into a pooled output `WorkerTable`.
    fn build_distinct_output(
        &self,
        shape: &Shape,
        source_width: Count,
        kept: &[RowNumber],
        view: RowsView<'_>,
    ) -> C::Table {
        let width = Count::from(shape.as_ref().len());
        let out_rows = RowCount::from(kept.len());
        let mut out_cols = self.context.pool().list(width);
        if usize::from(width) > 0 {
            self.context.pool().take(out_rows, width, &mut out_cols);
        }
        let mut dst_cols = out_cols.0;
        for (col_idx, dst) in dst_cols
            .iter_mut()
            .enumerate()
            .take(usize::from(source_width))
        {
            let col_num = ColumnNumber::from(u32::try_from(col_idx).unwrap_or(u32::MAX));
            dst.extend(kept.iter().map(|&row| view.cell(col_num, row)));
        }
        self.context.wrap_owned(shape.clone(), out_rows, dst_cols)
    }

    /// Fast path for `DistinctKeys` over a single packed column (`Constant` / `Sequence` avoid sorting).
    fn keys_from_packed_words(&self, words: &Words, rows: RowCount) -> DistinctKeys {
        let row_len = usize::from(rows);
        if row_len == 0 {
            return DistinctKeys::default();
        }
        match words {
            Words::Constant(value) => DistinctKeys::from_storage(DistinctKeysStorage::Inline {
                word: *value,
                len: Count::from(1),
            }),
            Words::Sequence(base) => DistinctKeys::from_storage(DistinctKeysStorage::Sequence {
                base: *base,
                len: Count::from(row_len),
            }),
            Words::Byte(_, _) | Words::Short(_, _) | Words::Int(_, _) | Words::Full(_) => {
                let mut buf = self.context.rooms().take_key_scratch();
                buf.reserve(row_len);
                buf.extend([PackedPrefix(words, rows)]);
                self.finalize_sorted_keys(buf)
            }
        }
    }

    /// Sorts and deduplicates `buf`, wrapping it in shared `DistinctKeys` storage.
    fn finalize_sorted_keys(&self, mut buf: Vec<CellWord>) -> DistinctKeys {
        buf.sort_unstable();
        buf.dedup();
        let len = Count::from(buf.len());
        let rooms = self.context.rooms();
        let budgets = rooms.budgets();
        DistinctKeys::from_storage(DistinctKeysStorage::Shared(Rc::new(SharedKeyVec {
            words: buf,
            len,
            scratch: rooms.share_key_scratch(),
            max_vectors: budgets.key_scratch,
            max_capacity: budgets.key_scratch_cap,
        })))
    }
}
impl<C, G, I> DistinctServicePort<C> for DistinctService<C, G, I>
where
    C: WorkerTableServicePort<Kit = I>,
    I: Instruments,
    G: RowKeyServicePort,
{
    type Table = C::Table;
    fn distinct(&self, table: Self::Table) -> Self::Table {
        let rows_in = RowCount::from(&*table);
        let start = self.instruments.enter(StorePoint::TablesDistinct.into());
        let result = match TableView::from(&*table) {
            TableView::Attached(inner) => self.deduplicate_storage(&inner.storage).unwrap_or(table),
            TableView::Released => table,
        };
        let rows_out = RowCount::from(&*result);
        self.context.rooms().leave_rows(start, rows_in, rows_out);
        result
    }
    fn distinct_keys_for(&self, storage: &TableStorage, column: ColumnNumber) -> DistinctKeys {
        let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        match storage {
            TableStorage::Population(pop) if pop.pieces.len() == 1 => pop
                .pieces
                .first()
                .and_then(|piece| {
                    piece
                        .columns
                        .get(col_idx)
                        .map(|stored| (&stored.words, piece.rows))
                })
                .map_or_else(DistinctKeys::default, |(words, rows)| {
                    self.keys_from_packed_words(words, rows)
                }),
            TableStorage::Owned(owned) => {
                let mut buf = self.context.rooms().take_key_scratch();
                let row_len = usize::from(owned.rows);
                if let Some(col) = owned.columns.get(col_idx) {
                    buf.extend_from_slice(col.get(..row_len).unwrap_or(col));
                }
                self.finalize_sorted_keys(buf)
            }
            TableStorage::Filled(filled) => {
                let mut buf = self.context.rooms().take_key_scratch();
                let row_len = usize::from(filled.rows);
                buf.reserve(row_len);
                for row in 0..row_len {
                    buf.push(filled_cell_at(
                        filled,
                        column,
                        RowNumber::from(u32::try_from(row).unwrap_or(u32::MAX)),
                    ));
                }
                self.finalize_sorted_keys(buf)
            }
            TableStorage::Population(pop) => {
                let mut buf = self.context.rooms().take_key_scratch();
                buf.reserve(usize::from(pop.rows));
                for piece in &pop.pieces {
                    if let Some(stored) = piece.columns.get(col_idx) {
                        buf.extend([PackedPrefix(&stored.words, piece.rows)]);
                    }
                }
                self.finalize_sorted_keys(buf)
            }
        }
    }
}
/// Grouping compares arbitrary rows. Skip by ordinal before translating a single cell.
#[derive(Clone)]
struct ColumnWords<'a> {
    /// Original borrowed storage.
    view: RowsView<'a>,
    /// Column selected once per cursor.
    column: ColumnNumber,
    /// Next offset.
    position: RowCount,
    /// Exclusive upper bound.
    rows: RowCount,
}
impl Iterator for ColumnWords<'_> {
    type Item = CellWord;
    fn next(&mut self) -> Option<Self::Item> {
        self.nth(0)
    }
    fn nth(&mut self, n: usize) -> Option<Self::Item> {
        let index = usize::from(self.position).saturating_add(n);
        if index >= usize::from(self.rows) {
            self.position = self.rows;
            return None;
        }
        self.position = RowCount::from(index + 1);
        Some(self.view.cell(
            self.column,
            RowNumber::from(u32::try_from(index).unwrap_or(u32::MAX)),
        ))
    }
}

/// Borrowed source for first-occurrence grouping.
#[derive(Clone, Copy)]
enum RowsView<'a> {
    /// Rows already expressed in the run namespace.
    Plain(&'a [Vec<CellWord>]),
    /// Provider rows whose symbols use the file dictionary.
    Filled(&'a FilledInner),
}
impl RowsView<'_> {
    /// Read one comparison key in the current run namespace.
    fn cell(self, col: ColumnNumber, row: RowNumber) -> CellWord {
        match self {
            Self::Plain(columns) => slice_cell_at(columns, col, row),
            Self::Filled(filled) => filled_cell_at(filled, col, row),
        }
    }
}
/// Reads one cell from a columnar slice table, defaulting to `NULL_WORD` out of range.
#[inline]
fn slice_cell_at(columns: &[Vec<CellWord>], col: ColumnNumber, row: RowNumber) -> CellWord {
    let col_idx = usize::try_from(u32::from(col)).unwrap_or(usize::MAX);
    let row_idx = usize::try_from(u32::from(row)).unwrap_or(usize::MAX);
    columns
        .get(col_idx)
        .and_then(|cells| cells.get(row_idx))
        .copied()
        .unwrap_or(NULL_WORD)
}

/// Translates one cell of a `FilledInner` in place without allocating or copying columns.
#[inline]
fn filled_cell_at(filled: &FilledInner, col: ColumnNumber, row: RowNumber) -> CellWord {
    let col_idx = usize::try_from(u32::from(col)).unwrap_or(usize::MAX);
    let row_idx = usize::try_from(u32::from(row)).unwrap_or(usize::MAX);
    let Some(raw) = filled
        .columns
        .get(col_idx)
        .and_then(|cells| cells.get(row_idx))
        .copied()
    else {
        return NULL_WORD;
    };
    let kind = filled
        .shape
        .as_ref()
        .get(col_idx)
        .map_or(CellKind::Number, |decl| decl.kind);
    match kind {
        CellKind::Node => CellWord::from(NodeWord(raw)),
        CellKind::Symbol => filled
            .word_map
            .get()
            .map_or(raw, |map| CellWord::from(u64::from(u32::from(map[raw])))),
        CellKind::File | CellKind::Span | CellKind::Number | CellKind::Flag => raw,
    }
}

impl Default for DistinctKeys {
    /// Returns an empty `DistinctKeys` iterator without allocating.
    #[inline]
    fn default() -> Self {
        DistinctKeys::from_storage(DistinctKeysStorage::Inline {
            word: NULL_WORD,
            len: Count::from(0),
        })
    }
}
impl Iterator for DistinctKeys {
    type Item = CellWord;

    fn next(&mut self) -> Option<Self::Item> {
        let index = usize::from(self.cursor());
        let word = match self.storage() {
            DistinctKeysStorage::Inline { word, len } => {
                (index < usize::from(*len)).then_some(*word)
            }
            DistinctKeysStorage::Sequence { base, len } => (index < usize::from(*len)).then(|| {
                let offset = u64::try_from(index).unwrap_or(u64::MAX);
                CellWord::from(u64::from(*base).wrapping_add(offset))
            }),
            DistinctKeysStorage::Shared(shared) => {
                (index < usize::from(shared.len)).then(|| shared.words.get(index).copied())?
            }
        };
        if word.is_some() {
            self.advance();
        }
        word
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let remaining = self.len();
        (remaining, Some(remaining))
    }
}

impl ExactSizeIterator for DistinctKeys {
    fn len(&self) -> usize {
        let total = match self.storage() {
            DistinctKeysStorage::Inline { len, .. } | DistinctKeysStorage::Sequence { len, .. } => {
                usize::from(*len)
            }
            DistinctKeysStorage::Shared(shared) => usize::from(shared.len),
        };
        total.saturating_sub(usize::from(self.cursor()))
    }
}
