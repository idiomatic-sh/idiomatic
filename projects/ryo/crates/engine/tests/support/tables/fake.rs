use instrumentation::Instruments;
use ryo_table::answer_write::interface::AnswerWriteServicePort as AnswerWrite;
use ryo_table::column_read::interface::ColumnReadServicePort as ColumnRead;
use ryo_table::row_lookup::types::IndexSpare;
use ryo_table::stored_read::interface::StoredReadServicePort as StoredRead;
use ryo_table::table::errors::TableError;
use ryo_table::table::interface::TableServicePort;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{
    AnswerLocation, CellColumn, CellKind, CellWord, Count, DirectSlice, FileRenumbering, Half,
    MatchedRows, PackedColumn, RowBuffer, RowCount, RowNumber, WordMap, WordRenumbering,
};
use ryo_table::table_columns::interface::TableColumnsServicePort as TableColumns;
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_table::table_read::interface::TableReadServicePort as TableRead;
use ryo_table::table_write::interface::TableWriteServicePort as TableWrite;
use ryo_table::tables::interface::TablesServicePort as StoreFactory;
use ryo_table::tables::types::WorkerShare;
use ryo_tree::trees::interface::TreesServicePort;
use std::cell::{Cell, OnceCell};
use std::cmp::Ordering;
use std::rc::Rc;
use std::sync::{Arc, Mutex, OnceLock};
// Self-contained worker-local `Tables` / `StoreFactory` double with column pooling and optional crossing observation.

mod factory;

/// Allocate one spare for this worker's row lookup.
pub(crate) fn table(kit: impl Instruments) -> impl TableServicePort {
    let keys = ryo_table::row_key::factory::new(kit.clone());
    let lookup = ryo_table::row_lookup::factory::new(kit.clone(), IndexSpare::default());
    ryo_table::factory::new(kit, keys, lookup)
}

/// Select the same grammar, text and posting services for every replay in this suite.
pub(crate) fn trees<I>(kit: I) -> impl TreesServicePort
where
    I: Instruments,
{
    let indexes = table(kit.clone()).row_lookup();
    let lookup = ryo_tree::tree_lookup::factory::new(
        kit.clone(),
        indexes,
        ryo_tree::numbering::factory::new(kit.clone()),
        ryo_tree::tree_text::factory::new(kit.clone()),
    );
    let cursor = kit.clone();
    ryo_tree::factory::new(
        kit.clone(),
        lookup.clone(),
        move || {
            ryo_tree::tree_read::factory::new(
                kit.clone(),
                ryo_tree::numbering::factory::new(kit.clone()),
                lookup.clone(),
                ryo_tree::tree_write::factory::new(kit.clone()),
            )
        },
        move || ryo_tree::locate::factory::new(cursor.clone()),
    )
}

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

/// Worker-local pooled [`StoreFactory`], [`Tables`], and [`PackTables`] test double.
#[derive(Debug)]
pub(crate) struct Store<C = NoCount> {
    /// Reusable column vectors stored inside a [`Contents::Pool`] carrier.
    pub(crate) pool: Arc<Mutex<Contents>>,
    /// Crossing counter hook shared with tables created by this worker.
    pub(crate) counter: C,
}

impl<C> Store<C>
where
    C: CrossingCounter,
{
    /// Constructs a [`Store`] carrying `counter`.
    pub(crate) fn new(counter: C) -> Self {
        Self {
            pool: Arc::new(Mutex::new(Contents::empty_pool())),
            counter,
        }
    }
}

impl Store<NoCount> {
    /// Creates a `Written` columns carrier.
    pub(crate) fn written_contents(columns: Vec<Vec<CellWord>>) -> Contents {
        Contents {
            kind: ContentsKind::Written,
            columns,
            ..Contents::default()
        }
    }

    /// Creates a `Filled` columns carrier.
    pub(crate) fn filled_contents(columns: Vec<Vec<CellWord>>) -> Contents {
        Contents {
            kind: ContentsKind::Filled,
            columns,
            ..Contents::default()
        }
    }

    /// Compacts an owned buffer or adopts it at full width.
    pub(crate) fn packed_owned(words: Vec<CellWord>) -> Contents {
        match compact(words.iter().copied()) {
            PackingChoice::Compact(stored) => stored,
            PackingChoice::FullWidth => Contents {
                kind: ContentsKind::PackedWords,
                words,
                ..Contents::default()
            },
        }
    }
}

impl Default for Store<NoCount> {
    fn default() -> Self {
        Self::new(NoCount)
    }
}

impl<C> StoreFactory for Store<C>
where
    C: CrossingCounter,
{
    type Store = Self;
    fn packed<'a>(&self, packed: &'a FakePacked) -> impl StoredRead + 'a + use<'a, C>
    where
        Self: 'a,
    {
        packed.clone()
    }

    fn worker(&self, _share: WorkerShare) -> Self::Store {
        Self::new(self.counter.clone())
    }
}

/// Sorted distinct key iterator independent of the source table lifetime.
#[derive(Clone, Debug)]
pub(crate) struct DistinctKeys {
    /// Shared immutable slice of sorted unique words.
    pub(crate) words: Rc<[CellWord]>,
    /// Next element index.
    pub(crate) next: usize,
}

impl Iterator for DistinctKeys {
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

impl ExactSizeIterator for DistinctKeys {}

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

/// A single posting list sorted by word, then by input position within each word.
type ColumnIndex = Box<[RowNumber]>;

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
    pub payload: Vec<Contents>,
    /// Lazily constructed equality postings per column.
    pub indexes: Vec<OnceLock<ColumnIndex>>,
}

/// Result of inspecting a column's value range for compaction.
enum PackingChoice {
    /// Values fit in a compact representation.
    Compact(Contents),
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
        return PackingChoice::Compact(Contents::packed_constant(first.into()));
    }
    if consecutive {
        return PackingChoice::Compact(Contents::packed_sequence(first));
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
    PackingChoice::Compact(Contents::packed_offsets(low, width, offsets))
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
pub(super) fn mapped_half(mapping: &[Half], index: u64) -> u64 {
    usize::try_from(index)
        .ok()
        .and_then(|pos| mapping.get(pos))
        .map_or(0_u64, |val| u64::from(u32::from(*val)))
}

/// Remaps one cell word of `kind` through file and symbol renumberings.
pub(super) fn remap_word(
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
                Contents { kind: ContentsKind::PackedConstant(word), .. } if *word == self.0.home || u64::from(*word) == NULL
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
        let width = shape.as_ref().len();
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
                        PackingChoice::FullWidth => Store::packed_owned(source.collect()),
                    }
                }
                PackedColumn::Translated(cells) if cells.len() == rows => {
                    Store::packed_owned(cells)
                }
                PackedColumn::Translated(_) => return Err(TableError::UnequalColumnLengths),
                PackedColumn::Constant(word) => Contents::packed_constant(word),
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
            indexes: shape.as_ref().iter().map(|_| OnceLock::new()).collect(),
        })))
    }
}

impl StoredRead for FakePacked {
    fn width(&self) -> Count {
        self.0.shape.as_ref().len().into()
    }

    fn kind(&self, column: ColumnNumber) -> CellKind {
        self.0
            .shape
            .as_ref()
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
    pub(crate) shape: Shape,
    /// Kept rows in publication order inside a [`Contents::Answers`] carrier.
    pub(crate) data: Contents,
}

impl StoredRead for FakeAnswers {
    fn width(&self) -> Count {
        (self.shape.as_ref().len() + 2_usize).into()
    }

    fn kind(&self, column: ColumnNumber) -> CellKind {
        self.shape
            .as_ref()
            .get(slot_index(u32::from(column)))
            .map_or(CellKind::Number, |decl| decl.kind)
    }

    fn rows(&self) -> RowCount {
        self.data.answers.len().into()
    }

    fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord {
        let Some((words, line, col)) = self.data.answers.get(slot_index(u32::from(row))) else {
            return NULL.into();
        };
        let col_idx = slot_index(u32::from(column));
        words
            .get(col_idx)
            .copied()
            .unwrap_or_else(|| u64::from(if col_idx == words.len() { *line } else { *col }).into())
    }
}

/// Shared worker-local table handle whose clones never copy cell data.
#[derive(Debug)]
pub(crate) struct TestTable<C = NoCount>(Rc<LocalTable<C>>);

impl<C> Clone for TestTable<C> {
    fn clone(&self) -> Self {
        Self(Rc::clone(&self.0))
    }
}

impl<C> TestTable<C> {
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

/// Discriminant tagging which storage payload a [`Contents`] carrier holds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum ContentsKind {
    /// Engine-written owned columns (`columns`).
    #[default]
    Written,
    /// Language-filled columns awaiting lazy translation (`columns`).
    Filled,
    /// Cross-file population pieces read in place (`population`).
    Population,
    /// Worker-local reusable column buffers (`columns` = spare, `fill_spares`).
    Pool,
    /// Packed column: one repeated word across all rows.
    PackedConstant(CellWord),
    /// Packed column: consecutive values starting at base.
    PackedSequence(u64),
    /// Packed column: narrow little-endian offsets from a base value.
    PackedOffsets(u64, usize, Vec<u8>),
    /// Packed column: full-width cell words (`words`).
    PackedWords,
    /// Published answer rows paired with source `(line, column)` coordinates (`answers`).
    Answers,
}

/// Backing storage carrier for tables, pools, packed columns, and answers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Contents {
    /// Active payload variant.
    pub(crate) kind: ContentsKind,
    /// Owned column vectors (for `Written`, `Filled`, and `Pool` spares).
    pub(crate) columns: Vec<Vec<CellWord>>,
    /// Packed pieces (for `Population`).
    pub(crate) population: Vec<FakePacked>,
    /// Shape-keyed fill spare buffers (for `Pool`).
    pub(crate) fill_spares: Vec<(Shape, Vec<Vec<CellWord>>)>,
    /// Full-width packed words (for `PackedWords`).
    pub(crate) words: Vec<CellWord>,
    /// Published answer rows paired with `(line, column)` (for `Answers`).
    pub(crate) answers: Vec<(Box<[CellWord]>, u32, u32)>,
}

impl Contents {
    /// Creates an empty column buffer pool carrier.
    pub(crate) fn empty_pool() -> Self {
        Self {
            kind: ContentsKind::Pool,
            ..Self::default()
        }
    }

    /// Creates a `Population` carrier.
    pub(crate) fn population(population: Vec<FakePacked>) -> Self {
        Self {
            kind: ContentsKind::Population,
            population,
            ..Self::default()
        }
    }

    /// Creates a `PackedConstant` carrier.
    pub(crate) fn packed_constant(word: CellWord) -> Self {
        Self {
            kind: ContentsKind::PackedConstant(word),
            ..Self::default()
        }
    }

    /// Creates a `PackedSequence` carrier.
    pub(crate) fn packed_sequence(base: u64) -> Self {
        Self {
            kind: ContentsKind::PackedSequence(base),
            ..Self::default()
        }
    }

    /// Creates a `PackedOffsets` carrier.
    pub(crate) fn packed_offsets(base: u64, width: usize, offsets: Vec<u8>) -> Self {
        Self {
            kind: ContentsKind::PackedOffsets(base, width, offsets),
            ..Self::default()
        }
    }

    /// Creates an `Answers` carrier with initial capacity `room`.
    pub(crate) fn answers_with_capacity(room: usize) -> Self {
        Self {
            kind: ContentsKind::Answers,
            answers: Vec::with_capacity(room),
            ..Self::default()
        }
    }

    /// Decodes one packed cell word at `row`.
    pub(crate) fn at(&self, row: usize) -> CellWord {
        match &self.kind {
            ContentsKind::PackedConstant(word) => *word,
            ContentsKind::PackedSequence(base) => base
                .saturating_add(u64::try_from(row).unwrap_or(u64::MAX))
                .into(),
            ContentsKind::PackedOffsets(base, width, bytes) => {
                let start = row.saturating_mul(*width);
                let end = start.saturating_add(*width);
                let mut offset = [0_u8; 8];
                if let (Some(src), Some(dst)) = (bytes.get(start..end), offset.get_mut(..*width)) {
                    dst.copy_from_slice(src);
                }
                base.saturating_add(u64::from_le_bytes(offset)).into()
            }
            ContentsKind::PackedWords => {
                self.words.get(row).copied().unwrap_or_else(|| NULL.into())
            }
            ContentsKind::Written
            | ContentsKind::Filled
            | ContentsKind::Population
            | ContentsKind::Pool
            | ContentsKind::Answers => NULL.into(),
        }
    }
}

/// Per-column lazy translation, posting index, and distinct-key caches.
#[derive(Debug, Default)]
pub(crate) struct Postings {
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
    pub columns: Vec<Postings>,
    /// Installed word mapping for filled symbol columns.
    pub words: OnceCell<WordMap>,
    /// Crossing counter hook for reads through this table.
    pub counter: C,
}

impl<C> LocalTable<C> {
    /// Allocates one shared [`LocalTable`].
    pub(crate) fn new(shape: Shape, rows: usize, data: Contents, counter: C) -> Rc<Self> {
        let columns = shape.as_ref().iter().map(|_| Postings::default()).collect();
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

/// Underlying storage borrowed by a [`TestReader`].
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
pub(crate) struct TestReader<'t, C = NoCount> {
    /// Borrowed table or population piece.
    source: Source<'t, C>,
    /// Borrowed crossing counter.
    counter: &'t C,
}

impl<C> Clone for TestReader<'_, C> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<C> Copy for TestReader<'_, C> {}

impl<'t, C> TestReader<'t, C>
where
    C: CrossingCounter,
{
    /// Retain the table borrow in an owned cursor for an escaping row iterator.
    pub(crate) fn into_column(self, column: ColumnNumber) -> TestCursor<'t, C> {
        let col_idx = slot_index(u32::from(column));
        if matches!(self.source, Source::Local(_, true)) {
            self.counter.on_raw_column();
        }
        self.maybe_cache(col_idx, 4_usize);
        TestCursor {
            reader: self,
            col_idx,
        }
    }

    /// Opens a reader over a local table in raw or bound mode.
    pub(crate) fn local(table: &'t LocalTable<C>, raw: bool) -> Self {
        Self {
            source: Source::Local(table, raw),
            counter: &table.counter,
        }
    }

    /// Translates one raw language cell word without allocating.
    fn translate(table: &LocalTable<C>, col_idx: usize, value: CellWord) -> CellWord {
        let kind = table
            .shape
            .as_ref()
            .get(col_idx)
            .map_or(CellKind::Number, |decl| decl.kind);
        match kind {
            CellKind::Node if u64::from(value) != NULL => {
                (u64::from(value) & u64::from(u32::MAX)).into()
            }
            CellKind::Symbol => table
                .words
                .get()
                .map_or(value, |mapping| u64::from(u32::from(mapping[value])).into()),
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
            Source::Local(table, raw) => match &table.data.kind {
                ContentsKind::Written => table
                    .data
                    .columns
                    .get(col_idx)
                    .and_then(|vec| vec.get(row))
                    .copied()
                    .unwrap_or_else(|| NULL.into()),
                ContentsKind::Filled if raw => table
                    .data
                    .columns
                    .get(col_idx)
                    .and_then(|vec| vec.get(row))
                    .copied()
                    .unwrap_or_else(|| NULL.into()),
                ContentsKind::Filled => {
                    if let Some(cached) = table
                        .columns
                        .get(col_idx)
                        .and_then(|cache| cache.translated.get())
                    {
                        return cached.get(row).copied().unwrap_or_else(|| NULL.into());
                    }
                    let raw_word = table
                        .data
                        .columns
                        .get(col_idx)
                        .and_then(|vec| vec.get(row))
                        .copied()
                        .unwrap_or_else(|| NULL.into());
                    Self::translate(table, col_idx, raw_word)
                }
                ContentsKind::Population => {
                    let mut remaining = row;
                    for piece in &table.data.population {
                        if remaining < piece.0.rows {
                            return piece.cell(ordinal(remaining).into(), ordinal(col_idx).into());
                        }
                        remaining = remaining.saturating_sub(piece.0.rows);
                    }
                    NULL.into()
                }
                ContentsKind::Pool
                | ContentsKind::PackedConstant(_)
                | ContentsKind::PackedSequence(_)
                | ContentsKind::PackedOffsets(..)
                | ContentsKind::PackedWords
                | ContentsKind::Answers => NULL.into(),
            },
        }
    }

    /// Records a scalar or cursor read at the table boundary.
    fn count(self, cursor: bool) {
        let fact = matches!(
            self.source,
            Source::Local(
                LocalTable {
                    data: Contents {
                        kind: ContentsKind::Filled,
                        ..
                    },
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
        if table.data.kind != ContentsKind::Filled {
            return;
        }
        let cols = &table.data.columns;
        let needs_translation = table
            .shape
            .as_ref()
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

impl<C> StoredRead for TestReader<'_, C>
where
    C: CrossingCounter,
{
    fn width(&self) -> Count {
        match self.source {
            Source::Local(table, _) => table.shape.as_ref().len().into(),
            Source::Piece(piece) => piece.width(),
        }
    }

    fn kind(&self, column: ColumnNumber) -> CellKind {
        match self.source {
            Source::Local(table, _) => table
                .shape
                .as_ref()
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

/// Borrowed cursor on a single column of a [`TestReader`].
#[derive(Debug)]
pub(crate) struct TestCursor<'t, C> {
    /// Parent table reader.
    reader: TestReader<'t, C>,
    /// Physical column ordinal.
    col_idx: usize,
}

impl<C> Clone for TestCursor<'_, C> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<C> Copy for TestCursor<'_, C> {}

impl<C> ColumnRead for TestCursor<'_, C>
where
    C: CrossingCounter,
{
    fn at(&self, row: RowNumber) -> CellWord {
        self.reader.count(true);
        self.reader.word(slot_index(u32::from(row)), self.col_idx)
    }
    fn direct_slice(&self) -> DirectSlice<'_> {
        DirectSlice::Translated
    }
}

impl<C> TableColumns for TestReader<'_, C>
where
    C: CrossingCounter,
{
    type Cursor<'c>
        = TestCursor<'c, C>
    where
        Self: 'c;

    fn column(&self, column: ColumnNumber) -> Self::Cursor<'_> {
        self.into_column(column)
    }
}

impl<C> TableRead for TestReader<'_, C>
where
    C: CrossingCounter,
{
    fn matching(&self, column: ColumnNumber, key: CellWord, into: &mut RowBuffer) {
        into.0.clear();
        into.0.extend_from_slice(self.rows_of(column, key).0);
    }

    fn rows_of(&self, column: ColumnNumber, key: CellWord) -> MatchedRows<'_> {
        let col_idx = slot_index(u32::from(column));
        let word = |row: RowNumber| u64::from(self.word(slot_index(u32::from(row)), col_idx));
        let build = || {
            let mut rows: ColumnIndex = (0..usize::from(self.rows()))
                .map(|row| RowNumber::from(ordinal(row)))
                .collect();
            rows.sort_unstable_by_key(|&row| (word(row), row));
            rows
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
        let rows = index.map_or(&[][..], AsRef::as_ref);
        let target = u64::from(key);
        let start = rows.partition_point(|&row| word(row) < target);
        let end = rows.partition_point(|&row| word(row) <= target);
        MatchedRows(rows.get(start..end).unwrap_or_default())
    }

    fn find(&self, column: ColumnNumber, key: CellWord) -> impl Iterator<Item = RowNumber> + '_ {
        let col_idx = slot_index(u32::from(column));
        let constant = match self.source {
            Source::Piece(piece) => match piece.0.payload.get(col_idx) {
                Some(Contents {
                    kind: ContentsKind::PackedConstant(word),
                    ..
                }) => Some(*word),
                _ => None,
            },
            Source::Local(..) => None,
        };
        let end = if constant.is_some_and(|word| word != key) {
            0
        } else {
            usize::from(self.rows())
        };
        (0..end)
            .filter(move |&row| constant.is_some() || self.word(row, col_idx) == key)
            .map(|row| ordinal(row).into())
    }
}

/// Iterator over matching population pieces or a single local table.
#[derive(Debug)]
pub(crate) struct FakePieces<'t, C> {
    /// Target table.
    table: &'t LocalTable<C>,
    /// Next piece index.
    next: usize,
    /// Optional home-file filter for `KeyReach::FilePieces`.
    home: Option<u64>,
}

impl<'t, C> FakePieces<'t, C> {
    /// Creates a piece iterator over `table`.
    pub(crate) fn new(table: &'t LocalTable<C>, home: Option<u64>) -> Self {
        Self {
            table,
            next: 0_usize,
            home,
        }
    }
}

impl<'t, C> Iterator for FakePieces<'t, C>
where
    C: CrossingCounter,
{
    type Item = TestReader<'t, C>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.table.data.kind == ContentsKind::Population {
            let pieces = &self.table.data.population;
            while let Some(piece) = pieces.get(self.next) {
                self.next += 1_usize;
                if self
                    .home
                    .is_none_or(|target| target == u64::from(piece.0.home))
                {
                    return Some(TestReader {
                        source: Source::Piece(piece),
                        counter: &self.table.counter,
                    });
                }
            }
            return None;
        }
        if self.next == 0_usize {
            self.next = 1_usize;
            return Some(TestReader::local(self.table, false));
        }
        None
    }
}

/// Writer and filler assembling columns for a [`TestTable`].
#[derive(Debug)]
pub(crate) struct TestWriter<C = NoCount> {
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
    pool: Arc<Mutex<Contents>>,
    /// Crossing counter hook.
    counter: C,
    /// Optional answer rows buffer when opened via `write_answers`.
    answers: Contents,
}

impl<C> Drop for TestWriter<C> {
    fn drop(&mut self) {
        if !self.spare.is_empty()
            && let Ok(mut guard) = self.pool.lock()
        {
            for mut buf in self.spare.drain(..) {
                buf.clear();
                guard.columns.push(buf);
            }
        }
    }
}

impl<C> TestWriter<C>
where
    C: CrossingCounter,
{
    /// Opens a writer pre-allocating `prefix` columns with capacity for `room` rows.
    pub(crate) fn new(
        shape: &Shape,
        room: usize,
        prefix: usize,
        pool: Arc<Mutex<Contents>>,
        use_pool: bool,
        counter: C,
    ) -> Self {
        let mut cols = Vec::with_capacity(shape.as_ref().len());
        if let Ok(mut guard) = pool.lock() {
            for _ in 0_usize..prefix {
                let mut cells = if use_pool {
                    guard.columns.pop().unwrap_or_default()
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
            answers: Contents::answers_with_capacity(0_usize),
        }
    }

    /// Opens a writer configured for collecting answer rows.
    pub(crate) fn for_answers(
        shape: &Shape,
        room: usize,
        pool: Arc<Mutex<Contents>>,
        counter: C,
    ) -> Self {
        Self {
            shape: shape.clone(),
            cols: Vec::new(),
            pre_acquired: 0_usize,
            filled_columns: 0_usize,
            next_take: 0_usize,
            rows: 0_usize,
            spare: Vec::new(),
            pool,
            counter,
            answers: Contents::answers_with_capacity(room),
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
            if let Ok(mut guard) = self.pool.lock() {
                guard.columns.push(returned);
            }
        }
        self.filled_columns = self.filled_columns.saturating_add(1_usize);
    }

    /// Validates a provider fill and publishes it as a shared [`TestTable`].
    pub(crate) fn validate(mut self) -> Result<TestTable<C>, TableError> {
        let width = self.shape.as_ref().len();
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
        Ok(TestTable::new(LocalTable::new(
            shape,
            rows,
            Store::filled_contents(cols),
            counter,
        )))
    }

    /// Copy columns in destination order, preserving the row count of zero-width inputs.
    fn copy(
        &mut self,
        columns: impl ExactSizeIterator<Item = impl Iterator<Item = CellWord>>,
        rows: RowCount,
    ) {
        let col_count = columns.len();
        let row_count = usize::from(rows);
        if self.cols.len() < col_count {
            self.cols.resize_with(col_count, Vec::new);
        }
        let mut gathered = 0_usize;
        for (dst, column) in self.cols.iter_mut().zip(columns) {
            dst.reserve(row_count);
            dst.extend(column);
            gathered = gathered.saturating_add(row_count);
        }
        self.counter.on_set_call(gathered);
        self.filled_columns = self.filled_columns.max(col_count);
        self.rows = self.rows.saturating_add(row_count);
    }
}

impl<C> TableFill for TestWriter<C>
where
    C: CrossingCounter,
{
    fn take(&mut self) -> CellColumn {
        if let Some(buf) = self.spare.pop() {
            return CellColumn(buf);
        }
        let idx = self.next_take.max(self.filled_columns);
        let buf = if idx < self.pre_acquired
            && let Some(slot_buf) = self.cols.get_mut(idx)
        {
            let mut taken = std::mem::take(slot_buf);
            taken.clear();
            taken
        } else {
            self.pool
                .lock()
                .ok()
                .and_then(|mut guard| guard.columns.pop())
                .unwrap_or_default()
        };
        self.next_take = idx.saturating_add(1_usize);
        CellColumn(buf)
    }

    fn column(&mut self, cells: CellColumn) {
        self.install_column(cells.0);
    }
}

impl<C> TableWrite for TestWriter<C>
where
    C: CrossingCounter,
{
    type Table = TestTable<C>;

    fn row(&mut self, cells: &[CellWord]) {
        let width = self.shape.as_ref().len();
        if self.cols.len() < width {
            self.cols.resize_with(width, Vec::new);
        }
        for (col, &word) in self.cols.iter_mut().zip(cells) {
            col.push(word);
        }
        self.filled_columns = width;
        self.rows = self.rows.saturating_add(1_usize);
    }

    fn column(&mut self, cells: CellColumn) {
        self.install_column(cells.0);
    }

    fn gather(
        &mut self,
        columns: impl ExactSizeIterator<Item = impl Iterator<Item = CellWord>>,
        rows: RowCount,
    ) {
        self.copy(columns, rows);
    }

    fn append(
        &mut self,
        columns: impl ExactSizeIterator<Item = impl Iterator<Item = CellWord>>,
        rows: RowCount,
    ) {
        self.copy(columns, rows);
    }

    fn finish(mut self) -> Self::Table {
        let width = self.shape.as_ref().len();
        if self.cols.len() < width {
            self.cols.resize_with(width, Vec::new);
        }
        let shape = self.shape.clone();
        let rows = self.rows;
        let cols = std::mem::take(&mut self.cols);
        let counter = self.counter.clone();
        TestTable::new(LocalTable::new(
            shape,
            rows,
            Store::written_contents(cols),
            counter,
        ))
    }
}

impl<C> AnswerWrite for TestWriter<C>
where
    C: CrossingCounter,
{
    type Table = FakeAnswers;

    fn answer(&mut self, words: Box<[CellWord]>, location: AnswerLocation) {
        self.answers
            .answers
            .push((words, u32::from(location.line), u32::from(location.column)));
    }

    fn finish(mut self) -> Self::Table {
        let data = std::mem::replace(&mut self.answers, Contents::answers_with_capacity(0_usize));
        FakeAnswers {
            shape: self.shape.clone(),
            data,
        }
    }
}
