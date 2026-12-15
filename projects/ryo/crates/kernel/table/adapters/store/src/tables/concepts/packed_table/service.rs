//! `StoredReadServicePort`, schema interning, and coordinator renumbering for `PackedTable`.

use super::types::{HomeFile, PackedId, PackedTable, SchemaHash, SchemaInterner};
use crate::tables::concepts::packed_words as words_service;
use crate::tables::concepts::packed_words::types::{SequenceNumber, StoredWords, Words, WordsId};
use crate::tables::concepts::worker_room::types::WorkerRoom;
use crate::tables::constants::{NODE_FILE_SHIFT, NODE_LOW_MASK, NULL, NULL_WORD};
use crate::tables::types::{StoreCount, StorePoint};
use core::hash::{Hash as _, Hasher as _};
use rustc_hash::FxHasher;

use ryo_table::stored_read::interface::StoredReadServicePort;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::ColumnNumber;
use ryo_table::table::types::Count;
use ryo_table::table::types::FileRenumbering;
use ryo_table::table::types::RowCount;
use ryo_table::table::types::RowNumber;
use ryo_table::table::types::WordRenumbering;
use std::rc::Rc;
use std::sync::Arc;

impl PackedId {
    /// Mints a standalone `PackedId` with a fresh random origin (for isolated unit tests).
    #[cfg(test)]
    #[must_use = "discarding the packed id loses the minted test identity"]
    pub(crate) fn standalone() -> Self {
        Self {
            origin: words_service::random_origin_id(),
            seq: SequenceNumber(0),
        }
    }
}

/// Allocates the next monotonic sequence number from `interner`.
fn next_seq(interner: &mut SchemaInterner) -> SequenceNumber {
    let seq = interner.next_seq;
    interner.next_seq = SequenceNumber(seq.0.wrapping_add(1));
    seq
}

/// Allocates the next monotonic `PackedId` from `interner`.
fn next_packed_id(interner: &mut SchemaInterner) -> PackedId {
    PackedId {
        origin: interner.origin,
        seq: next_seq(interner),
    }
}

/// Allocates the next monotonic `WordsId` from `interner`.
fn next_words_id(interner: &mut SchemaInterner) -> WordsId {
    WordsId {
        origin: interner.origin,
        seq: next_seq(interner),
    }
}

impl PackedTable {
    /// Builds a `PackedTable` with an explicit `PackedId`, canonical shape, row count, home file, and columns.
    pub(crate) fn from_parts_with_id(
        id: PackedId,
        shape: Shape,
        rows: RowCount,
        home: HomeFile,
        columns: Arc<[Arc<StoredWords>]>,
    ) -> Self {
        Self {
            id,
            shape,
            rows,
            home,
            columns,
        }
    }

    /// Builds a `PackedTable` with a fresh standalone `PackedId`.
    #[cfg(test)]
    pub(crate) fn from_parts(
        shape: Shape,
        rows: RowCount,
        home: HomeFile,
        columns: Arc<[Arc<StoredWords>]>,
    ) -> Self {
        Self::from_parts_with_id(PackedId::standalone(), shape, rows, home, columns)
    }

    /// Returns the stable domain identifier of this packed block.
    pub(crate) fn id(&self) -> PackedId {
        self.id
    }

    /// Borrows the canonical `Shape`.
    pub(crate) fn shape(&self) -> &Shape {
        &self.shape
    }

    /// Returns the row count of this packed block.
    pub(crate) fn row_count(&self) -> RowCount {
        self.rows
    }

    /// Returns the home file ordinal of this packed block.
    pub(crate) fn home(&self) -> HomeFile {
        self.home
    }

    /// Borrows the shared packed column slice.
    pub(crate) fn columns(&self) -> &Arc<[Arc<StoredWords>]> {
        &self.columns
    }
}

/// Computes a content hash of a `Shape`'s ordered column names and kinds.
#[must_use = "discarding the schema hash loses the interning bucket key"]
pub(crate) fn shape_hash(shape: &Shape) -> SchemaHash {
    let mut hasher = FxHasher::default();
    for column in shape.as_ref() {
        column.name.as_ref().hash(&mut hasher);
        column.kind.hash(&mut hasher);
    }
    SchemaHash(hasher.finish())
}

/// Interns `shape` by content (never by pointer identity), returning a shared canonical clone.
pub(crate) fn intern_shape(interner: &mut SchemaInterner, shape: &Shape) -> Shape {
    let hash = shape_hash(shape);
    let bucket = interner.buckets.entry(hash).or_default();
    if let Some(existing) = bucket.iter().find(|candidate| *candidate == shape) {
        return existing.clone();
    }
    let canonical = shape.clone();
    bucket.push(canonical.clone());
    canonical
}

/// Remaps a packed block once at the coordinator (build 139's `CarriedBlock::receive`).
/// Untouched columns (`Span`, `Number`, `Flag`) retain their exact `Arc<Words>` backing identity.
#[must_use = "discarding the renumbered block drops the coordinator mapping"]
pub(crate) fn renumber(
    packed: &PackedTable,
    files: FileRenumbering<'_>,
    words: WordRenumbering<'_>,
    interner: &mut SchemaInterner,
) -> PackedTable {
    let shape = intern_shape(interner, packed.shape());
    let row_count = packed.row_count();
    let row_len = usize::from(row_count);
    let home = if row_len == 0 {
        HomeFile(0)
    } else {
        let index = usize::try_from(packed.home().0).unwrap_or(usize::MAX);
        HomeFile(files.0.get(index).copied().map_or(0, u32::from))
    };
    if row_len == 0 {
        return PackedTable::from_parts_with_id(
            next_packed_id(interner),
            shape,
            RowCount::from(0),
            home,
            Arc::clone(packed.columns()),
        );
    }
    let declared = shape.as_ref();
    debug_assert_eq!(
        packed.columns().len(),
        declared.len(),
        "packed column count must match declared shape width"
    );
    let mut next_columns = Vec::with_capacity(packed.columns().len());
    for (col_words, col_decl) in packed.columns().iter().zip(declared.iter()) {
        if !matches!(
            col_decl.kind,
            CellKind::File | CellKind::Node | CellKind::Symbol
        ) {
            next_columns.push(Arc::clone(col_words));
            continue;
        }
        let remapped = match &col_words.words {
            Words::Constant(value) => {
                Words::Constant(remap_word(col_decl.kind, *value, files, words))
            }
            Words::Sequence(_)
            | Words::Byte(_, _)
            | Words::Short(_, _)
            | Words::Int(_, _)
            | Words::Full(_) => {
                let mut dst = Vec::with_capacity(row_len);
                words_service::append(&col_words.words, row_count, &mut dst);
                for cell in &mut dst {
                    *cell = remap_word(col_decl.kind, *cell, files, words);
                }
                words_service::pack_owned(dst)
            }
        };
        next_columns.push(Arc::new(StoredWords::new(
            next_words_id(interner),
            remapped,
        )));
    }
    PackedTable::from_parts_with_id(
        next_packed_id(interner),
        shape,
        row_count,
        home,
        Arc::from(next_columns),
    )
}

/// Remaps one File, Node (file half only), or Symbol word while preserving `NULL`.
#[inline]
fn remap_word(
    kind: CellKind,
    word: CellWord,
    files: FileRenumbering<'_>,
    words: WordRenumbering<'_>,
) -> CellWord {
    let raw = u64::from(word);
    if raw == NULL {
        return NULL_WORD;
    }
    match kind {
        CellKind::File => {
            let index = usize::try_from(raw).unwrap_or(usize::MAX);
            files
                .0
                .get(index)
                .copied()
                .map_or(NULL_WORD, |half| CellWord::from(u64::from(u32::from(half))))
        }
        CellKind::Node => {
            let file_half = usize::try_from(raw >> NODE_FILE_SHIFT).unwrap_or(usize::MAX);
            files.0.get(file_half).copied().map_or(NULL_WORD, |half| {
                let mapped = u64::from(u32::from(half));
                CellWord::from((mapped << NODE_FILE_SHIFT) | (raw & NODE_LOW_MASK))
            })
        }
        CellKind::Symbol => {
            let index = usize::try_from(raw).unwrap_or(usize::MAX);
            words
                .0
                .get(index)
                .copied()
                .map_or(NULL_WORD, |half| CellWord::from(u64::from(u32::from(half))))
        }
        CellKind::Span | CellKind::Number | CellKind::Flag => word,
    }
}

impl StoredReadServicePort for &PackedTable {
    fn width(&self) -> Count {
        Count::from(self.shape().as_ref().len())
    }

    fn kind(&self, column: ColumnNumber) -> CellKind {
        let index = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        self.shape()
            .as_ref()
            .get(index)
            .map_or(CellKind::Number, |decl| decl.kind)
    }

    fn rows(&self) -> RowCount {
        self.row_count()
    }

    fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord {
        if !usize::try_from(u32::from(row)).is_ok_and(|idx| idx < usize::from(self.row_count())) {
            return NULL_WORD;
        }
        let col_index = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        self.columns()
            .get(col_index)
            .map_or(NULL_WORD, |stored| words_service::at(&stored.words, row))
    }
}

use instrumentation::Instruments;

use super::interface::PackedTableServicePort;

/// Remap carried tables into a worker’s file and symbol namespaces.
pub(super) struct PackedTableService<I>
where
    I: Instruments,
{
    /// Injected room.
    room: Rc<WorkerRoom>,
    /// Injected instruments.
    instruments: I,
}
impl<I> PackedTableService<I>
where
    I: Instruments,
{
    /// Retain this worker's configured inputs.
    pub(super) fn new(room: Rc<WorkerRoom>, instruments: I) -> Self {
        Self { room, instruments }
    }
}
impl<I> PackedTableServicePort for PackedTableService<I>
where
    I: Instruments,
{
    fn receive(
        &self,
        packed: &PackedTable,
        files: FileRenumbering<'_>,
        words: WordRenumbering<'_>,
    ) -> PackedTable {
        let start = self.instruments.enter(StorePoint::TablesRenumber.into());
        let remapped = renumber(packed, files, words, &mut self.room.schemas.borrow_mut());
        let count = |name: StoreCount, rows: RowCount| instrumentation::MeasurementCount {
            name: name.into(),
            value: u64::try_from(usize::from(rows)).unwrap_or(u64::MAX).into(),
        };
        self.instruments.leave(
            start,
            &[
                count(StoreCount::RowsIn, packed.row_count()),
                count(StoreCount::RowsOut, remapped.row_count()),
            ],
        );
        remapped
    }
}
