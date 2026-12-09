// Self-contained worker-local `Tables` / `StoreFactory` double with column pooling and optional crossing observation.

use instrumentation::Off;
use ryo_table::row_lookup::service as row_lookup;
use ryo_table::table::service::{columns as shape_columns, run_word};
use ryo_table::{
    AnswerLocation, AnswerWrite, CellKind, CellWord, ColumnIndex, ColumnNumber, ColumnRead, Count,
    FileRenumbering, Half, IndexBuilder, IndexSpare, KeyReach, MatchedRows, PackTables,
    PackedColumn, PopulationEquality, RowCount, RowHit, RowNumber, Shape, StoreFactory, StoredRead,
    TableColumns, TableError, TableFill, TableRead, TableWrite, Tables, WordMap, WordRenumbering,
    WorkerShare,
};
use std::cell::{Cell, OnceCell, RefCell};
use std::cmp::Ordering;
use std::rc::Rc;
use std::sync::{Arc, OnceLock};

/// Boundary counter hook observed by [`FakeStore`] readers and writers.
pub(crate) trait CrossingCounter: Clone + Default + Send + Sync {
    /// Records one scalar (`cursor == false`) or cursor (`cursor == true`) cell read.
    fn on_read(&self, fact: bool, cursor: bool);
    /// Records one column cursor opened on raw untranslated provider words.
    fn on_raw_column(&self);
    /// Records one bulk `gather` or `append` call copying `gathered` cells.
    fn on_set_call(&self, gathered: usize);
}

/// Zero-cost no-op [`CrossingCounter`] for unit tests, allocation tests, and benchmarks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct NoCount;

impl CrossingCounter for NoCount {
    #[inline]
    fn on_read(&self, _fact: bool, _cursor: bool) {}
    #[inline]
    fn on_raw_column(&self) {}
    #[inline]
    fn on_set_call(&self, _gathered: usize) {}
}

/// Worker-local reusable column buffers avoiding steady-state per-row allocations.
#[derive(Debug, Default)]
pub(crate) struct ColumnPool {
    /// Reusable owned column vectors cleared for subsequent writes.
    pub spare: Vec<Vec<CellWord>>,
    /// Reusable fill column vectors keyed by shape.
    pub fill_spares: Vec<(Shape, Vec<Vec<CellWord>>)>,
}

/// Shared [`StoreFactory`] opening independent worker-local [`FakeStore`] instances.
#[derive(Clone, Debug)]
pub(crate) struct FakeStores<C = NoCount>(pub C);

impl Default for FakeStores<NoCount> {
    fn default() -> Self {
        Self(NoCount)
    }
}

impl<C> StoreFactory for FakeStores<C>
where
    C: CrossingCounter,
{
    type Store = FakeStore<C>;

    fn worker(&self, _share: WorkerShare) -> Self::Store {
        FakeStore {
            indexes: IndexBuilder::new(Off),
            pool: Rc::new(RefCell::new(ColumnPool::default())),
            counter: self.0.clone(),
        }
    }
}

/// Worker-local [`Tables`] and [`PackTables`] implementation with column pooling.
#[derive(Debug)]
pub(crate) struct FakeStore<C = NoCount> {
    /// Index builder used for lazy column postings.
    indexes: IndexBuilder<Off>,
    /// Reusable column vectors shared between this worker's store and open writers.
    pool: Rc<RefCell<ColumnPool>>,
    /// Crossing counter hook shared with tables created by this worker.
    counter: C,
}

impl<C> Default for FakeStore<C>
where
    C: CrossingCounter,
{
    fn default() -> Self {
        Self {
            indexes: IndexBuilder::new(Off),
            pool: Rc::new(RefCell::new(ColumnPool::default())),
            counter: C::default(),
        }
    }
}

/// Sorted distinct key iterator independent of the source table lifetime.
#[derive(Clone, Debug)]
pub(crate) struct FakeKeys {
    /// Shared immutable slice of sorted unique words.
    words: Rc<[CellWord]>,
    /// Next element index.
    next: usize,
}

impl Iterator for FakeKeys {
    type Item = CellWord;

    fn next(&mut self) -> Option<Self::Item> {
        let word = self.words.get(self.next).copied()?;
        self.next += 1_usize;
        Some(word)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let remaining = self.words.len().saturating_sub(self.next);
        (remaining, Some(remaining))
    }
}

impl ExactSizeIterator for FakeKeys {}

/// Checks row addition for overflow before indexing.
fn sum_rows(left: usize, right: usize) -> Result<usize, TableError> {
    left.checked_add(right).ok_or(TableError::TooManyRows)
}

impl<C> PackTables for FakeStore<C>
where
    C: CrossingCounter,
{
    type Table = FakeTable<C>;
    type Packed = FakePacked;

    fn columns<'t>(&self, table: &'t Self::Table) -> impl TableColumns + Copy + 't + use<'t, C>
    where
        Self: 't,
    {
        self.read(table)
    }

    fn pack(
        &mut self,
        table: &Self::Table,
        origin: CellWord,
        columns: impl IntoIterator<Item = PackedColumn, IntoIter: ExactSizeIterator>,
    ) -> Result<Self::Packed, TableError> {
        let reader = self.read(table);
        FakePacked::capture(
            usize::from(reader.rows()),
            |row, col| reader.word(row, col),
            table.shape(),
            origin,
            columns,
        )
    }
}

impl<C> Tables for FakeStore<C>
where
    C: CrossingCounter,
{
    type Reader<'t>
        = FakeReader<'t, C>
    where
        Self: 't;
    type Prepared = Shape;
    type Writer = FakeWriter<C>;
    type Filler = FakeWriter<C>;
    type Validated = FakeTable<C>;
    type Answers = FakeAnswers;
    type AnswerWriter = FakeAnswerWriter;
    type DistinctKeys = FakeKeys;
    type Pieces<'t>
        = FakePieces<'t, C>
    where
        Self: 't;

    fn read<'t>(&self, table: &'t Self::Table) -> Self::Reader<'t>
    where
        Self: 't,
    {
        FakeReader::local(table.inner(), false, self.indexes)
    }

    fn prepare(&mut self, shape: &Shape) -> Self::Prepared {
        shape.clone()
    }

    fn write(&mut self, shape: &Self::Prepared, room: RowCount) -> Self::Writer {
        FakeWriter::new(
            shape,
            usize::from(room),
            shape_columns(shape).len(),
            Rc::clone(&self.pool),
            true,
            self.counter.clone(),
        )
    }

    fn write_prefix(&mut self, shape: &Self::Prepared, source: &impl StoredRead) -> Self::Writer {
        FakeWriter::new(
            shape,
            usize::from(source.rows()),
            usize::from(source.width()),
            Rc::clone(&self.pool),
            true,
            self.counter.clone(),
        )
    }

    fn write_retained(&mut self, shape: &Self::Prepared, room: RowCount) -> Self::Writer {
        FakeWriter::new(
            shape,
            usize::from(room),
            shape_columns(shape).len(),
            Rc::clone(&self.pool),
            false,
            self.counter.clone(),
        )
    }

    fn write_filled(&mut self, shape: &Self::Prepared) -> Self::Filler {
        let mut writer = FakeWriter::new(
            shape,
            0_usize,
            0_usize,
            Rc::clone(&self.pool),
            false,
            self.counter.clone(),
        );
        let spares = {
            let mut pool = self.pool.borrow_mut();
            pool.fill_spares
                .iter()
                .position(|(cached, _)| cached == shape)
                .map(|idx| pool.fill_spares.swap_remove(idx).1)
        };
        if let Some(buffers) = spares {
            writer.adopt_spares(buffers);
        }
        writer
    }

    fn filled(&mut self, fill: Self::Filler) -> Result<Self::Validated, TableError> {
        fill.validate()
    }

    fn raw<'t>(&self, slot: &'t Self::Validated) -> impl TableColumns + Copy + 't + use<'t, C>
    where
        Self: 't,
    {
        FakeReader::local(slot.inner(), true, self.indexes)
    }

    fn bind_words(&mut self, slot: &Self::Validated, make: impl FnOnce() -> WordMap) {
        let inner = slot.inner();
        if inner.rows != 0_usize
            && shape_columns(&inner.shape)
                .iter()
                .any(|col| col.kind == CellKind::Symbol)
        {
            let _map = inner.words.get_or_init(make);
        }
    }

    fn bound(&self, slot: &Self::Validated) -> Self::Table {
        slot.clone()
    }

    fn distinct(&mut self, table: Self::Table) -> Self::Table {
        let row_count = table.inner().rows;
        let mut order: Vec<usize> = (0_usize..row_count).collect();
        let reader = self.read(&table);
        order.sort_unstable_by(|&first, &second| {
            reader.compare_rows(first, second).then(first.cmp(&second))
        });
        order.dedup_by(|first, second| reader.compare_rows(*first, *second).is_eq());
        if order.len() == row_count {
            return table;
        }
        order.sort_unstable();
        let width = shape_columns(table.shape()).len();
        let columns: Vec<Vec<CellWord>> = (0_usize..width)
            .map(|col| order.iter().map(|&row| reader.word(row, col)).collect())
            .collect();
        FakeTable::new(LocalTable::new(
            table.shape().clone(),
            order.len(),
            Contents::Written(columns),
            self.counter.clone(),
        ))
    }

    fn each_key(&self, table: &Self::Table, column: ColumnNumber) -> Self::DistinctKeys {
        let col_idx = slot_index(u32::from(column));
        let reader = self.read(table);
        let words = table.inner().columns.get(col_idx).map_or_else(
            || Rc::from(Vec::new()),
            |cache| {
                let cached = cache.keys.get_or_init(|| {
                    let mut vals: Vec<CellWord> = (0_usize..table.inner().rows)
                        .map(|row| reader.word(row, col_idx))
                        .collect();
                    vals.sort_unstable();
                    vals.dedup();
                    Rc::from(vals)
                });
                Rc::clone(cached)
            },
        );
        FakeKeys {
            words,
            next: 0_usize,
        }
    }

    fn same_rows(&self, left: &Self::Table, right: &Self::Table) -> PopulationEquality {
        let (left_in, right_in) = (left.inner(), right.inner());
        let equal = left_in.shape == right_in.shape
            && match (&left_in.data, &right_in.data) {
                (Contents::Population(l_pieces), Contents::Population(r_pieces)) => {
                    l_pieces == r_pieces
                }
                (Contents::Population(_), _) | (_, Contents::Population(_)) => false,
                _ => {
                    let width = shape_columns(&left_in.shape).len();
                    left_in.rows == right_in.rows
                        && (0_usize..left_in.rows).all(|row| {
                            (0_usize..width).all(|col| {
                                self.read(left).word(row, col) == self.read(right).word(row, col)
                            })
                        })
                }
            };
        if equal {
            PopulationEquality::Same
        } else {
            PopulationEquality::Different
        }
    }

    fn release(&mut self, table: Self::Table) {
        if let Some(local) = table.into_unique() {
            let mut pool = self.pool.borrow_mut();
            match local.data {
                Contents::Written(mut cols) => {
                    for col in &mut cols {
                        col.clear();
                    }
                    pool.spare.append(&mut cols);
                }
                Contents::Filled(mut cols) => {
                    for col in &mut cols {
                        col.clear();
                    }
                    pool.fill_spares.push((local.shape, cols));
                }
                Contents::Population(_) => {}
            }
        }
    }

    fn renumber(
        &mut self,
        packed: Self::Packed,
        files: FileRenumbering<'_>,
        words: WordRenumbering<'_>,
    ) -> Self::Packed {
        packed.remap(files, words)
    }

    fn population(
        &mut self,
        shape: &Self::Prepared,
        pieces: &[&Self::Packed],
    ) -> Result<Self::Table, TableError> {
        let mut rows = 0_usize;
        if let Some(first) = pieces.first() {
            for piece in pieces {
                if piece.shape() != first.shape() {
                    return Err(TableError::ProviderShapesDiffer {
                        existing: first.shape().clone(),
                        incoming: piece.shape().clone(),
                    });
                }
                rows = sum_rows(rows, usize::from(piece.rows()))?;
            }
            if shape != first.shape() {
                return Err(TableError::ShapesDiffer);
            }
        }
        let retained: Vec<FakePacked> = pieces
            .iter()
            .filter(|piece| usize::from(piece.rows()) > 0_usize)
            .map(|piece| (*piece).clone())
            .collect();
        Ok(FakeTable::new(LocalTable::new(
            shape.clone(),
            rows,
            Contents::Population(retained),
            self.counter.clone(),
        )))
    }

    fn write_answers(&mut self, shape: &Self::Prepared, room: RowCount) -> Self::AnswerWriter {
        FakeAnswerWriter::new(shape, usize::from(room))
    }

    fn pieces<'t>(
        &self,
        table: &'t Self::Table,
        column: ColumnNumber,
        key: CellWord,
    ) -> Self::Pieces<'t>
    where
        Self: 't,
    {
        let col_idx = slot_index(u32::from(column));
        let col_kind = shape_columns(table.shape())
            .get(col_idx)
            .map_or(CellKind::Number, |decl| decl.kind);
        let reach = self.reach(table, column);
        let home = (reach == KeyReach::FilePieces && u64::from(key) != NULL).then(|| {
            let bits = u64::from(key);
            if col_kind == CellKind::Node {
                bits >> u32::BITS
            } else {
                bits
            }
        });
        FakePieces::new(table.inner(), home, self.indexes)
    }

    fn reach(&self, table: &Self::Table, column: ColumnNumber) -> KeyReach {
        let Contents::Population(pieces) = &table.inner().data else {
            return KeyReach::EveryPiece;
        };
        let col_idx = slot_index(u32::from(column));
        let Some(decl) = shape_columns(table.shape()).get(col_idx) else {
            return KeyReach::EveryPiece;
        };
        match decl.kind {
            CellKind::Node => KeyReach::FilePieces,
            CellKind::File => {
                let all_local = pieces
                    .iter()
                    .all(|piece| piece.is_home_file_column(col_idx));
                if all_local {
                    KeyReach::FilePieces
                } else {
                    KeyReach::EveryPiece
                }
            }
            CellKind::Symbol | CellKind::Span | CellKind::Number | CellKind::Flag => {
                KeyReach::EveryPiece
            }
        }
    }
}

/// Raw null sentinel word in carried tables.
pub(crate) const NULL: u64 = u64::MAX;

/// Converts a host offset to the table's 32-bit ordinal.
pub(crate) fn ordinal(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}

/// Converts a 32-bit table ordinal to a host slice index.
pub(crate) fn slot_index(count: u32) -> usize {
    usize::try_from(count).unwrap_or(usize::MAX)
}

/// Sendable packed table block shared cheaply across clones.
#[derive(Clone, Debug)]
pub(crate) struct FakePacked(pub Arc<PackedBlock>);

/// Immutable packed payload for one file crossing.
#[derive(Debug)]
pub(crate) struct PackedBlock {
    /// Original schema.
    pub shape: Shape,
    /// Mapped source file identity.
    pub home: CellWord,
    /// Row count independent of width.
    pub rows: usize,
    /// Compacted columns in schema order.
    pub payload: Vec<StoredColumn>,
    /// Lazily constructed equality postings per column.
    pub indexes: Vec<OnceLock<ColumnIndex>>,
}

/// Compact column representation retained inside a [`PackedBlock`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum StoredColumn {
    /// One repeated word across all rows.
    Constant(CellWord),
    /// Consecutive values starting at base.
    Sequence(u64),
    /// Narrow little-endian offsets from a base value.
    Offsets(u64, usize, Vec<u8>),
    /// Full-width cell words.
    Words(Vec<CellWord>),
}

/// Result of inspecting a column's value range for compaction.
enum PackingChoice {
    /// Values fit in a compact representation.
    Compact(StoredColumn),
    /// Values require full 64-bit cell width.
    FullWidth,
}

/// Chooses the narrowest representation for an exact-size sequence of cell words.
fn compact(cells: impl ExactSizeIterator<Item = CellWord> + Clone) -> PackingChoice {
    let first = cells.clone().next().map_or(NULL, u64::from);
    let mut low = first;
    let mut high = first;
    let mut consecutive = true;
    for (idx, cell) in cells.clone().enumerate() {
        let bits = u64::from(cell);
        low = low.min(bits);
        high = high.max(bits);
        consecutive &= u64::try_from(idx)
            .ok()
            .and_then(|offset| first.checked_add(offset))
            == Some(bits);
    }
    if low == high {
        return PackingChoice::Compact(StoredColumn::Constant(first.into()));
    }
    if consecutive {
        return PackingChoice::Compact(StoredColumn::Sequence(first));
    }
    let width = match high - low {
        0_u64..=255_u64 => 1_usize,
        256_u64..=65_535_u64 => 2_usize,
        65_536_u64..=4_294_967_295_u64 => 4_usize,
        _ => return PackingChoice::FullWidth,
    };
    let mut offsets = Vec::with_capacity(width.saturating_mul(cells.len()));
    for cell in cells {
        let le = (u64::from(cell) - low).to_le_bytes();
        if let Some(slice) = le.get(..width) {
            offsets.extend_from_slice(slice);
        }
    }
    PackingChoice::Compact(StoredColumn::Offsets(low, width, offsets))
}

impl StoredColumn {
    /// Compacts an owned buffer or adopts it at full width.
    fn owned(words: Vec<CellWord>) -> Self {
        match compact(words.iter().copied()) {
            PackingChoice::Compact(stored) => stored,
            PackingChoice::FullWidth => Self::Words(words),
        }
    }

    /// Decodes one cell word at `row`.
    pub(crate) fn at(&self, row: usize) -> CellWord {
        match self {
            Self::Constant(word) => *word,
            Self::Sequence(base) => base
                .saturating_add(u64::try_from(row).unwrap_or(u64::MAX))
                .into(),
            Self::Offsets(base, width, bytes) => {
                let start = row.saturating_mul(*width);
                let end = start.saturating_add(*width);
                let mut offset = [0_u8; 8];
                if let (Some(src), Some(dst)) = (bytes.get(start..end), offset.get_mut(..*width)) {
                    dst.copy_from_slice(src);
                }
                base.saturating_add(u64::from_le_bytes(offset)).into()
            }
            Self::Words(words) => words.get(row).copied().unwrap_or_else(|| NULL.into()),
        }
    }
}

impl PartialEq for FakePacked {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
            || (self.0.home == other.0.home
                && self.0.shape == other.0.shape
                && self.0.rows == other.0.rows
                && self.0.payload == other.0.payload)
    }
}

impl Eq for FakePacked {}

/// Looks up `index` inside `mapping`, returning `0` if out of bounds.
fn mapped_half(mapping: &[Half], index: u64) -> u64 {
    usize::try_from(index)
        .ok()
        .and_then(|pos| mapping.get(pos))
        .map_or(0_u64, |val| u64::from(u32::from(*val)))
}

/// Remaps one cell word of `kind` through file and symbol renumberings.
fn remap_word(
    kind: CellKind,
    word: CellWord,
    files: FileRenumbering<'_>,
    words: WordRenumbering<'_>,
) -> CellWord {
    let bits = u64::from(word);
    if bits == NULL {
        return word;
    }
    match kind {
        CellKind::File => mapped_half(files.0, bits).into(),
        CellKind::Node => ((mapped_half(files.0, bits >> u32::BITS) << u32::BITS)
            | (bits & u64::from(u32::MAX)))
        .into(),
        CellKind::Symbol => mapped_half(words.0, bits).into(),
        CellKind::Span | CellKind::Number | CellKind::Flag => word,
    }
}

impl FakePacked {
    /// Returns the packed block's schema.
    pub(crate) fn shape(&self) -> &Shape {
        &self.0.shape
    }

    /// Returns true if column `col_idx` is constant and matches this block's home file or null.
    pub(crate) fn is_home_file_column(&self, col_idx: usize) -> bool {
        self.0.payload.get(col_idx).is_some_and(|stored| {
            matches!(
                stored,
                StoredColumn::Constant(word) if *word == self.0.home || u64::from(*word) == NULL
            )
        })
    }

    /// Packs columns from a table according to caller-provided descriptors.
    pub(crate) fn capture(
        rows: usize,
        word_at: impl Fn(usize, usize) -> CellWord,
        shape: &Shape,
        origin: CellWord,
        columns: impl IntoIterator<Item = PackedColumn, IntoIter: ExactSizeIterator>,
    ) -> Result<Self, TableError> {
        let mut iter = columns.into_iter();
        let width = shape_columns(shape).len();
        let mut payload = Vec::with_capacity(width);
        for col_idx in 0_usize..width {
            let descriptor = iter.next().ok_or_else(|| TableError::WrongColumnCount {
                filled: col_idx.into(),
                shape: width.into(),
            })?;
            let stored = match descriptor {
                PackedColumn::Original => {
                    let source = (0_usize..rows).map(|row| word_at(row, col_idx));
                    match compact(source.clone()) {
                        PackingChoice::Compact(item) => item,
                        PackingChoice::FullWidth => StoredColumn::Words(source.collect()),
                    }
                }
                PackedColumn::Translated(cells) if cells.len() == rows => {
                    StoredColumn::owned(cells)
                }
                PackedColumn::Translated(_) => return Err(TableError::UnequalColumnLengths),
                PackedColumn::Constant(word) => StoredColumn::Constant(word),
            };
            payload.push(stored);
        }
        let extra = iter.count();
        if extra > 0_usize {
            return Err(TableError::WrongColumnCount {
                filled: (width + extra).into(),
                shape: width.into(),
            });
        }
        Ok(Self(Arc::new(PackedBlock {
            shape: shape.clone(),
            home: if rows == 0_usize {
                0_u64.into()
            } else {
                origin
            },
            rows,
            payload,
            indexes: shape_columns(shape)
                .iter()
                .map(|_| OnceLock::new())
                .collect(),
        })))
    }

    /// Re-numbers file, node, and symbol columns into the receiving worker's namespace.
    pub(crate) fn remap(self, files: FileRenumbering<'_>, words: WordRenumbering<'_>) -> Self {
        let mut block = Arc::try_unwrap(self.0).unwrap_or_else(|shared| PackedBlock {
            shape: shared.shape.clone(),
            home: shared.home,
            rows: shared.rows,
            payload: shared.payload.clone(),
            indexes: shape_columns(&shared.shape)
                .iter()
                .map(|_| OnceLock::new())
                .collect(),
        });
        for (col_decl, data) in shape_columns(&block.shape).iter().zip(&mut block.payload) {
            if block.rows == 0_usize
                || !matches!(
                    col_decl.kind,
                    CellKind::File | CellKind::Node | CellKind::Symbol
                )
            {
                continue;
            }
            *data = match &*data {
                StoredColumn::Constant(word) => {
                    StoredColumn::Constant(remap_word(col_decl.kind, *word, files, words))
                }
                other @ (StoredColumn::Sequence(_)
                | StoredColumn::Offsets(..)
                | StoredColumn::Words(_)) => StoredColumn::owned(
                    (0_usize..block.rows)
                        .map(|row| remap_word(col_decl.kind, other.at(row), files, words))
                        .collect(),
                ),
            };
        }
        block.home = if block.rows == 0_usize {
            0_u64.into()
        } else {
            mapped_half(files.0, u64::from(block.home)).into()
        };
        block.indexes = shape_columns(&block.shape)
            .iter()
            .map(|_| OnceLock::new())
            .collect();
        Self(Arc::new(block))
    }
}

impl StoredRead for FakePacked {
    fn width(&self) -> Count {
        shape_columns(&self.0.shape).len().into()
    }

    fn kind(&self, column: ColumnNumber) -> CellKind {
        shape_columns(&self.0.shape)
            .get(slot_index(u32::from(column)))
            .map_or(CellKind::Number, |decl| decl.kind)
    }

    fn rows(&self) -> RowCount {
        self.0.rows.into()
    }

    fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord {
        self.0
            .payload
            .get(slot_index(u32::from(column)))
            .map_or_else(
                || NULL.into(),
                |stored| stored.at(slot_index(u32::from(row))),
            )
    }
}

/// Packed answer rows retaining payload words and source coordinates.
#[derive(Debug)]
pub(crate) struct FakeAnswers {
    /// Payload schema excluding trailing line and column coordinates.
    shape: Shape,
    /// Kept rows in publication order.
    data: Vec<(Box<[CellWord]>, AnswerLocation)>,
}

impl StoredRead for FakeAnswers {
    fn width(&self) -> Count {
        (shape_columns(&self.shape).len() + 2_usize).into()
    }

    fn kind(&self, column: ColumnNumber) -> CellKind {
        shape_columns(&self.shape)
            .get(slot_index(u32::from(column)))
            .map_or(CellKind::Number, |decl| decl.kind)
    }

    fn rows(&self) -> RowCount {
        self.data.len().into()
    }

    fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord {
        let Some((words, location)) = self.data.get(slot_index(u32::from(row))) else {
            return NULL.into();
        };
        let col_idx = slot_index(u32::from(column));
        words.get(col_idx).copied().unwrap_or_else(|| {
            u64::from(u32::from(if col_idx == words.len() {
                location.line
            } else {
                location.column
            }))
            .into()
        })
    }
}

/// Answer writer collecting boxed rows into [`FakeAnswers`].
#[derive(Debug)]
pub(crate) struct FakeAnswerWriter(FakeAnswers);

impl FakeAnswerWriter {
    /// Creates an answer writer pre-sized for `room` rows.
    pub(crate) fn new(shape: &Shape, room: usize) -> Self {
        Self(FakeAnswers {
            shape: shape.clone(),
            data: Vec::with_capacity(room),
        })
    }
}

impl AnswerWrite for FakeAnswerWriter {
    type Table = FakeAnswers;

    fn answer(&mut self, words: Box<[CellWord]>, location: AnswerLocation) {
        self.0.data.push((words, location));
    }

    fn finish(self) -> Self::Table {
        self.0
    }
}

/// Shared worker-local table handle whose clones never copy cell data.
#[derive(Debug)]
pub(crate) struct FakeTable<C = NoCount>(Rc<LocalTable<C>>);

impl<C> Clone for FakeTable<C> {
    fn clone(&self) -> Self {
        Self(Rc::clone(&self.0))
    }
}

impl<C> FakeTable<C> {
    /// Wraps a newly created [`LocalTable`].
    pub(crate) fn new(table: Rc<LocalTable<C>>) -> Self {
        Self(table)
    }

    /// Borrows the underlying [`LocalTable`].
    pub(crate) fn inner(&self) -> &LocalTable<C> {
        &self.0
    }

    /// Returns the table's schema.
    pub(crate) fn shape(&self) -> &Shape {
        &self.0.shape
    }

    /// Unwraps the inner table if this handle is uniquely owned.
    pub(crate) fn into_unique(self) -> Option<LocalTable<C>> {
        Rc::try_unwrap(self.0).ok()
    }
}

/// Backing storage variants for a worker-local table.
#[derive(Debug)]
pub(crate) enum Contents {
    /// Engine-written owned columns.
    Written(Vec<Vec<CellWord>>),
    /// Language-filled columns awaiting lazy translation.
    Filled(Vec<Vec<CellWord>>),
    /// Cross-file population pieces read in place.
    Population(Vec<FakePacked>),
}

/// Per-column lazy translation, posting index, and distinct-key caches.
#[derive(Debug, Default)]
pub(crate) struct ColumnCache {
    /// Number of reads requested before caching translated words.
    pub asked: Cell<usize>,
    /// Cached translated words for filled `Node` or `Symbol` columns.
    pub translated: OnceCell<Vec<CellWord>>,
    /// Lazily built equality posting list.
    pub index: OnceCell<ColumnIndex>,
    /// Cached sorted unique keys.
    pub keys: OnceCell<Rc<[CellWord]>>,
}

/// Shared worker-local table body.
#[derive(Debug)]
pub(crate) struct LocalTable<C> {
    /// Prepared logical schema.
    pub shape: Shape,
    /// Row count independent of width.
    pub rows: usize,
    /// Backing columns or population pieces.
    pub data: Contents,
    /// Per-column lazy caches.
    pub columns: Vec<ColumnCache>,
    /// Installed word mapping for filled symbol columns.
    pub words: OnceCell<WordMap>,
    /// Crossing counter hook for reads through this table.
    pub counter: C,
}

impl<C> LocalTable<C> {
    /// Allocates one shared [`LocalTable`].
    pub(crate) fn new(shape: Shape, rows: usize, data: Contents, counter: C) -> Rc<Self> {
        let columns = shape_columns(&shape)
            .iter()
            .map(|_| ColumnCache::default())
            .collect();
        Rc::new(Self {
            shape,
            rows,
            data,
            columns,
            words: OnceCell::new(),
            counter,
        })
    }
}

/// Underlying storage borrowed by a [`FakeReader`].
#[derive(Debug)]
enum Source<'t, C> {
    /// A worker-local table and whether raw untranslated words are exposed.
    Local(&'t LocalTable<C>, bool),
    /// One cross-file population piece borrowed in place.
    Piece(&'t FakePacked),
}

impl<C> Clone for Source<'_, C> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<C> Copy for Source<'_, C> {}

/// Copyable borrowed table reader that retains no owned cells.
#[derive(Debug)]
pub(crate) struct FakeReader<'t, C = NoCount> {
    /// Borrowed table or population piece.
    source: Source<'t, C>,
    /// Index builder for lazy postings.
    indexes: IndexBuilder<Off>,
    /// Borrowed crossing counter.
    counter: &'t C,
}

impl<C> Clone for FakeReader<'_, C> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<C> Copy for FakeReader<'_, C> {}

impl<'t, C> FakeReader<'t, C>
where
    C: CrossingCounter,
{
    /// Opens a reader over a local table in raw or bound mode.
    pub(crate) fn local(table: &'t LocalTable<C>, raw: bool, indexes: IndexBuilder<Off>) -> Self {
        Self {
            source: Source::Local(table, raw),
            indexes,
            counter: &table.counter,
        }
    }

    /// Translates one raw language cell word without allocating.
    fn translate(table: &LocalTable<C>, col_idx: usize, value: CellWord) -> CellWord {
        let kind = shape_columns(&table.shape)
            .get(col_idx)
            .map_or(CellKind::Number, |decl| decl.kind);
        match kind {
            CellKind::Node if u64::from(value) != NULL => {
                (u64::from(value) & u64::from(u32::MAX)).into()
            }
            CellKind::Symbol => table
                .words
                .get()
                .map_or(value, |mapping| run_word(mapping, value)),
            CellKind::Node
            | CellKind::File
            | CellKind::Span
            | CellKind::Number
            | CellKind::Flag => value,
        }
    }

    /// Reads one logical cell without incrementing crossing counters.
    pub(crate) fn word(self, row: usize, col_idx: usize) -> CellWord {
        match self.source {
            Source::Piece(piece) => piece.cell(ordinal(row).into(), ordinal(col_idx).into()),
            Source::Local(table, raw) => match &table.data {
                Contents::Written(cols) => cols
                    .get(col_idx)
                    .and_then(|vec| vec.get(row))
                    .copied()
                    .unwrap_or_else(|| NULL.into()),
                Contents::Filled(cols) if raw => cols
                    .get(col_idx)
                    .and_then(|vec| vec.get(row))
                    .copied()
                    .unwrap_or_else(|| NULL.into()),
                Contents::Filled(cols) => {
                    if let Some(cached) = table
                        .columns
                        .get(col_idx)
                        .and_then(|cache| cache.translated.get())
                    {
                        return cached.get(row).copied().unwrap_or_else(|| NULL.into());
                    }
                    let raw_word = cols
                        .get(col_idx)
                        .and_then(|vec| vec.get(row))
                        .copied()
                        .unwrap_or_else(|| NULL.into());
                    Self::translate(table, col_idx, raw_word)
                }
                Contents::Population(pieces) => {
                    let mut remaining = row;
                    for piece in pieces {
                        if remaining < piece.0.rows {
                            return piece.cell(ordinal(remaining).into(), ordinal(col_idx).into());
                        }
                        remaining = remaining.saturating_sub(piece.0.rows);
                    }
                    NULL.into()
                }
            },
        }
    }

    /// Records a scalar or cursor read at the table boundary.
    fn count(self, cursor: bool) {
        let fact = matches!(
            self.source,
            Source::Local(
                LocalTable {
                    data: Contents::Filled(_),
                    ..
                },
                _
            )
        );
        self.counter.on_read(fact, cursor);
    }

    /// Compares two rows lexicographically for `distinct`.
    pub(crate) fn compare_rows(self, first: usize, second: usize) -> Ordering {
        (0_usize..usize::from(self.width()))
            .map(|col_idx| self.word(first, col_idx).cmp(&self.word(second, col_idx)))
            .find(|ord| !ord.is_eq())
            .unwrap_or(Ordering::Equal)
    }

    /// Caches translated filled words once repeated reads justify materialization.
    fn maybe_cache(self, col_idx: usize, weight: usize) {
        let Source::Local(table, false) = self.source else {
            return;
        };
        let Contents::Filled(cols) = &table.data else {
            return;
        };
        let needs_translation = shape_columns(&table.shape)
            .get(col_idx)
            .is_some_and(|decl| matches!(decl.kind, CellKind::Node | CellKind::Symbol));
        if !needs_translation {
            return;
        }
        let Some(cache) = table.columns.get(col_idx) else {
            return;
        };
        if cache.translated.get().is_some() {
            return;
        }
        let asked = cache.asked.get().saturating_add(1_usize);
        cache.asked.set(asked);
        if asked.saturating_mul(weight) >= table.rows
            && let Some(raw_col) = cols.get(col_idx)
        {
            let _cached = cache.translated.get_or_init(|| {
                raw_col
                    .iter()
                    .map(|&word| Self::translate(table, col_idx, word))
                    .collect()
            });
        }
    }
}

impl<C> StoredRead for FakeReader<'_, C>
where
    C: CrossingCounter,
{
    fn width(&self) -> Count {
        match self.source {
            Source::Local(table, _) => shape_columns(&table.shape).len().into(),
            Source::Piece(piece) => piece.width(),
        }
    }

    fn kind(&self, column: ColumnNumber) -> CellKind {
        match self.source {
            Source::Local(table, _) => shape_columns(&table.shape)
                .get(slot_index(u32::from(column)))
                .map_or(CellKind::Number, |decl| decl.kind),
            Source::Piece(piece) => piece.kind(column),
        }
    }

    fn rows(&self) -> RowCount {
        match self.source {
            Source::Local(table, _) => table.rows.into(),
            Source::Piece(piece) => piece.rows(),
        }
    }

    fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord {
        self.count(false);
        let col_idx = slot_index(u32::from(column));
        self.maybe_cache(col_idx, 8_usize);
        self.word(slot_index(u32::from(row)), col_idx)
    }
}

/// Borrowed cursor on a single column of a [`FakeReader`].
#[derive(Debug)]
pub(crate) struct FakeColumn<'t, C> {
    /// Parent table reader.
    reader: FakeReader<'t, C>,
    /// Physical column ordinal.
    col_idx: usize,
}

impl<C> Clone for FakeColumn<'_, C> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<C> Copy for FakeColumn<'_, C> {}

impl<C> ColumnRead for FakeColumn<'_, C>
where
    C: CrossingCounter,
{
    fn at(&self, row: RowNumber) -> CellWord {
        self.reader.count(true);
        self.reader.word(slot_index(u32::from(row)), self.col_idx)
    }
}

impl<C> TableColumns for FakeReader<'_, C>
where
    C: CrossingCounter,
{
    type Cursor<'c>
        = FakeColumn<'c, C>
    where
        Self: 'c;

    fn column(&self, column: ColumnNumber) -> Self::Cursor<'_> {
        let col_idx = slot_index(u32::from(column));
        if matches!(self.source, Source::Local(_, true)) {
            self.counter.on_raw_column();
        }
        self.maybe_cache(col_idx, 4_usize);
        FakeColumn {
            reader: *self,
            col_idx,
        }
    }
}

impl<C> TableRead for FakeReader<'_, C>
where
    C: CrossingCounter,
{
    fn matching(&self, column: ColumnNumber, key: CellWord, into: &mut Vec<RowNumber>) {
        into.clear();
        into.extend_from_slice(self.rows_of(column, key).0);
    }

    fn rows_of(&self, column: ColumnNumber, key: CellWord) -> MatchedRows<'_> {
        let col_idx = slot_index(u32::from(column));
        let build = || {
            self.indexes.build(
                (0_usize..usize::from(self.rows()))
                    .map(|row| u64::from(self.word(row, col_idx)).into()),
                &mut IndexSpare::default(),
            )
        };
        let index = match self.source {
            Source::Local(table, _) => table
                .columns
                .get(col_idx)
                .map(|cache| cache.index.get_or_init(build)),
            Source::Piece(piece) => piece
                .0
                .indexes
                .get(col_idx)
                .map(|lock| lock.get_or_init(build)),
        };
        index.map_or(MatchedRows(&[]), |idx| {
            row_lookup::get(idx, u64::from(key).into())
        })
    }

    fn find(
        &self,
        column: ColumnNumber,
        key: CellWord,
        mut hit: impl FnMut(RowNumber) -> RowHit,
    ) -> RowHit {
        let col_idx = slot_index(u32::from(column));
        if let Source::Piece(piece) = self.source
            && let Some(StoredColumn::Constant(word)) = piece.0.payload.get(col_idx)
        {
            if *word != key {
                return RowHit::Miss;
            }
            for row in 0_usize..piece.0.rows {
                if hit(ordinal(row).into()) == RowHit::Hit {
                    return RowHit::Hit;
                }
            }
            return RowHit::Miss;
        }
        for row in 0_usize..usize::from(self.rows()) {
            if self.word(row, col_idx) == key && hit(ordinal(row).into()) == RowHit::Hit {
                return RowHit::Hit;
            }
        }
        RowHit::Miss
    }
}

/// Iterator over matching population pieces or a single local table.
#[derive(Debug)]
pub(crate) struct FakePieces<'t, C> {
    /// Target table.
    table: &'t LocalTable<C>,
    /// Index builder forwarded into piece readers.
    indexes: IndexBuilder<Off>,
    /// Next piece index.
    next: usize,
    /// Optional home-file filter for `KeyReach::FilePieces`.
    home: Option<u64>,
}

impl<'t, C> FakePieces<'t, C> {
    /// Creates a piece iterator over `table`.
    pub(crate) fn new(
        table: &'t LocalTable<C>,
        home: Option<u64>,
        indexes: IndexBuilder<Off>,
    ) -> Self {
        Self {
            table,
            indexes,
            next: 0_usize,
            home,
        }
    }
}

impl<'t, C> Iterator for FakePieces<'t, C>
where
    C: CrossingCounter,
{
    type Item = FakeReader<'t, C>;

    fn next(&mut self) -> Option<Self::Item> {
        if let Contents::Population(pieces) = &self.table.data {
            while let Some(piece) = pieces.get(self.next) {
                self.next += 1_usize;
                if self
                    .home
                    .is_none_or(|target| target == u64::from(piece.0.home))
                {
                    return Some(FakeReader {
                        source: Source::Piece(piece),
                        indexes: self.indexes,
                        counter: &self.table.counter,
                    });
                }
            }
            return None;
        }
        if self.next == 0_usize {
            self.next = 1_usize;
            return Some(FakeReader::local(self.table, false, self.indexes));
        }
        None
    }
}

/// Writer and filler assembling columns for a [`FakeTable`].
#[derive(Debug)]
pub(crate) struct FakeWriter<C = NoCount> {
    /// Prepared schema.
    shape: Shape,
    /// Columns written or pre-acquired in schema order.
    cols: Vec<Vec<CellWord>>,
    /// Number of pre-acquired columns at the front of `cols`.
    pre_acquired: usize,
    /// Number of columns populated so far.
    filled_columns: usize,
    /// Next column slot eligible for `TableFill::take`.
    next_take: usize,
    /// Logical row count.
    rows: usize,
    /// Shape-specific spares lent to a fill.
    spare: Vec<Vec<CellWord>>,
    /// Shared worker-local column pool.
    pool: Rc<RefCell<ColumnPool>>,
    /// Crossing counter hook.
    counter: C,
}

impl<C> Drop for FakeWriter<C> {
    fn drop(&mut self) {
        if !self.spare.is_empty() {
            let mut pool = self.pool.borrow_mut();
            for mut buf in self.spare.drain(..) {
                buf.clear();
                pool.spare.push(buf);
            }
        }
    }
}

impl<C> FakeWriter<C>
where
    C: CrossingCounter,
{
    /// Opens a writer pre-allocating `prefix` columns with capacity for `room` rows.
    pub(crate) fn new(
        shape: &Shape,
        room: usize,
        prefix: usize,
        pool: Rc<RefCell<ColumnPool>>,
        use_pool: bool,
        counter: C,
    ) -> Self {
        let mut cols = Vec::with_capacity(shape_columns(shape).len());
        {
            let mut guard = pool.borrow_mut();
            for _ in 0_usize..prefix {
                let mut cells = if use_pool {
                    guard.spare.pop().unwrap_or_default()
                } else {
                    Vec::new()
                };
                cells.reserve(room);
                cols.push(cells);
            }
        }
        Self {
            shape: shape.clone(),
            cols,
            pre_acquired: prefix,
            filled_columns: 0_usize,
            next_take: 0_usize,
            rows: 0_usize,
            spare: Vec::new(),
            pool,
            counter,
        }
    }

    /// Attaches shape-matched spare buffers for a provider fill.
    pub(crate) fn adopt_spares(&mut self, spares: Vec<Vec<CellWord>>) {
        self.spare = spares;
    }

    /// Installs one moved column into the next unfilled slot, recycling any displaced buffer.
    fn install_column(&mut self, cells: Vec<CellWord>) {
        if self.filled_columns == 0_usize {
            self.rows = cells.len();
        }
        let displaced = if let Some(slot_buf) = self.cols.get_mut(self.filled_columns) {
            std::mem::replace(slot_buf, cells)
        } else {
            self.cols.push(cells);
            Vec::new()
        };
        if displaced.capacity() > 0_usize {
            let mut returned = displaced;
            returned.clear();
            self.pool.borrow_mut().spare.push(returned);
        }
        self.filled_columns = self.filled_columns.saturating_add(1_usize);
    }

    /// Validates a provider fill and publishes it as a shared [`FakeTable`].
    pub(crate) fn validate(mut self) -> Result<FakeTable<C>, TableError> {
        let width = shape_columns(&self.shape).len();
        let submitted = self.filled_columns;
        let rows = self.cols.first().map_or(0_usize, Vec::len);
        if rows > 0_usize && submitted != width {
            return Err(TableError::WrongColumnCount {
                filled: submitted.into(),
                shape: width.into(),
            });
        }
        if self
            .cols
            .iter()
            .take(submitted)
            .any(|col| col.len() != rows)
        {
            return Err(TableError::UnequalColumnLengths);
        }
        self.cols.truncate(submitted);
        if self.cols.len() < width {
            self.cols.resize_with(width, Vec::new);
        }
        let shape = self.shape.clone();
        let cols = std::mem::take(&mut self.cols);
        let counter = self.counter.clone();
        Ok(FakeTable::new(LocalTable::new(
            shape,
            rows,
            Contents::Filled(cols),
            counter,
        )))
    }

    /// Copies selected rows across `columns` using one borrowed cursor per source column.
    fn copy<R>(
        &mut self,
        from: &impl TableColumns,
        rows: &R,
        columns: impl Iterator<Item = ColumnNumber>,
        col_count: usize,
        row_count: usize,
    ) where
        R: Iterator<Item = RowNumber> + Clone,
    {
        if self.cols.len() < col_count {
            self.cols.resize_with(col_count, Vec::new);
        }
        let mut gathered = 0_usize;
        for (dst, col_num) in self.cols.iter_mut().zip(columns) {
            let cursor = from.column(col_num);
            dst.reserve(row_count);
            dst.extend(rows.clone().map(|row| cursor.at(row)));
            gathered = gathered.saturating_add(row_count);
        }
        self.counter.on_set_call(gathered);
        self.filled_columns = self.filled_columns.max(col_count);
        self.rows = self.rows.saturating_add(row_count);
    }
}

impl<C> TableFill for FakeWriter<C>
where
    C: CrossingCounter,
{
    fn take(&mut self) -> Vec<CellWord> {
        if let Some(buf) = self.spare.pop() {
            return buf;
        }
        let idx = self.next_take.max(self.filled_columns);
        let buf = if idx < self.pre_acquired
            && let Some(slot_buf) = self.cols.get_mut(idx)
        {
            let mut taken = std::mem::take(slot_buf);
            taken.clear();
            taken
        } else {
            self.pool.borrow_mut().spare.pop().unwrap_or_default()
        };
        self.next_take = idx.saturating_add(1_usize);
        buf
    }

    fn column(&mut self, cells: Vec<CellWord>) {
        self.install_column(cells);
    }
}

impl<C> TableWrite for FakeWriter<C>
where
    C: CrossingCounter,
{
    type Table = FakeTable<C>;

    fn row(&mut self, cells: &[CellWord]) {
        let width = shape_columns(&self.shape).len();
        if self.cols.len() < width {
            self.cols.resize_with(width, Vec::new);
        }
        for (col, &word) in self.cols.iter_mut().zip(cells) {
            col.push(word);
        }
        self.filled_columns = width;
        self.rows = self.rows.saturating_add(1_usize);
    }

    fn column(&mut self, cells: Vec<CellWord>) {
        self.install_column(cells);
    }

    fn gather(&mut self, from: &impl TableColumns, rows: &[RowNumber], columns: &[ColumnNumber]) {
        self.copy(
            from,
            &rows.iter().copied(),
            columns.iter().copied(),
            columns.len(),
            rows.len(),
        );
    }

    fn append(&mut self, from: &impl TableColumns) {
        let count = usize::from(from.rows());
        let width = usize::from(from.width());
        self.copy(
            from,
            &(0_usize..count).map(|row| ordinal(row).into()),
            (0_usize..width).map(|col| ordinal(col).into()),
            width,
            count,
        );
    }

    fn finish(mut self) -> Self::Table {
        let width = shape_columns(&self.shape).len();
        if self.cols.len() < width {
            self.cols.resize_with(width, Vec::new);
        }
        let shape = self.shape.clone();
        let rows = self.rows;
        let cols = std::mem::take(&mut self.cols);
        let counter = self.counter.clone();
        FakeTable::new(LocalTable::new(
            shape,
            rows,
            Contents::Written(cols),
            counter,
        ))
    }
}
