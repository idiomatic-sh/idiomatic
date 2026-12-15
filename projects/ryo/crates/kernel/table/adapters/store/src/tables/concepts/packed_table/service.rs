//! `StoredReadServicePort`, schema interning, and coordinator renumbering for `PackedTable`.
#[cfg(test)]
use crate::tables::concepts::packed_words::types::OriginId;

use super::types::{HomeFile, PackedId, PackedTable, SchemaHash, SchemaInterner};
use crate::tables::concepts::packed_words::types::PackedPrefix;
use crate::tables::concepts::packed_words::types::{SequenceNumber, StoredWords, Words, WordsId};
use crate::tables::concepts::worker_room::interface::WorkerRoomServicePort;
use crate::tables::constants::{NODE_FILE_SHIFT, NODE_LOW_MASK, NULL, NULL_WORD};
use crate::tables::types::{StoreCount, StorePoint};
use core::hash::{Hash as _, Hasher as _};
use rustc_hash::FxHasher;

use ryo_table::stored_read::interface::StoredReadServicePort;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::FileRenumbering;
use ryo_table::table::types::RowCount;
use ryo_table::table::types::WordRenumbering;
use std::rc::Rc;
use std::sync::Arc;

impl PackedId {
    /// Mints a standalone `PackedId` with a fresh random origin (for isolated unit tests).
    #[cfg(test)]
    #[must_use = "discarding the packed id loses the minted test identity"]
    pub(crate) fn standalone() -> Self {
        Self {
            origin: OriginId::default(),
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
}
impl From<&Shape> for SchemaHash {
    /// Computes a content hash of a `Shape`'s ordered column names and kinds.
    fn from(shape: &Shape) -> Self {
        let mut hasher = FxHasher::default();
        for column in shape.as_ref() {
            column.name.as_ref().hash(&mut hasher);
            column.kind.hash(&mut hasher);
        }
        SchemaHash(hasher.finish())
    }
}
/// Remaps a packed block once at the coordinator (build 139's `CarriedBlock::receive`).
/// Untouched columns (`Span`, `Number`, `Flag`) retain their exact `Arc<Words>` backing identity.
#[must_use = "discarding the renumbered block drops the coordinator mapping"]
fn renumber(
    packed: &PackedTable,
    files: FileRenumbering<'_>,
    words: WordRenumbering<'_>,
    shape: Shape,
    interner: &mut SchemaInterner,
) -> PackedTable {
    let row_count = packed.rows;
    let row_len = usize::from(row_count);
    let home = if row_len == 0 {
        HomeFile(0)
    } else {
        let index = usize::try_from(packed.home.0).unwrap_or(usize::MAX);
        HomeFile(files.0.get(index).copied().map_or(0, u32::from))
    };
    if row_len == 0 {
        return PackedTable::from_parts_with_id(
            next_packed_id(interner),
            shape,
            RowCount::from(0),
            home,
            Arc::clone(&packed.columns),
        );
    }
    let declared = shape.as_ref();
    debug_assert_eq!(
        packed.columns.len(),
        declared.len(),
        "packed column count must match declared shape width"
    );
    let mut next_columns = Vec::with_capacity(packed.columns.len());
    for (col_words, col_decl) in packed.columns.iter().zip(declared.iter()) {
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
                dst.extend([PackedPrefix(&col_words.words, row_count)]);
                for cell in &mut dst {
                    *cell = remap_word(col_decl.kind, *cell, files, words);
                }
                Words::from(dst)
            }
        };
        next_columns.push(Arc::new(StoredWords {
            id: next_words_id(interner),
            words: remapped,
        }));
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

use instrumentation::Instruments;

use super::interface::PackedTableServicePort;

/// Remap carried tables into a worker’s file and symbol namespaces.
pub(super) struct PackedTableService<I, R, F>
where
    I: Instruments,
{
    /// Injected room.
    room: Rc<R>,
    /// Bind a read service to a packed block.
    read: F,
    /// Injected instruments.
    instruments: I,
}
impl<I, R, F> PackedTableService<I, R, F>
where
    I: Instruments,
{
    /// Retain this worker's configured inputs.
    pub(super) fn new(room: Rc<R>, read: F, instruments: I) -> Self {
        Self {
            room,
            read,
            instruments,
        }
    }
}
impl<I, R, F, V> PackedTableServicePort for PackedTableService<I, R, F>
where
    I: Instruments,
    R: WorkerRoomServicePort,
    F: Fn(&PackedTable) -> V,
    V: StoredReadServicePort + 'static,
{
    type Reader = V;
    fn inspect(&self, packed: &PackedTable) -> Self::Reader {
        (self.read)(packed)
    }
    fn receive(
        &self,
        packed: &PackedTable,
        files: FileRenumbering<'_>,
        words: WordRenumbering<'_>,
    ) -> PackedTable {
        let start = self.instruments.enter(StorePoint::TablesRenumber.into());
        let shape = self.room.intern_shape(&packed.shape);
        let room = self.room.share_room();
        let remapped = renumber(packed, files, words, shape, &mut room.schemas.borrow_mut());
        let count = |name: StoreCount, rows: RowCount| instrumentation::MeasurementCount {
            name: name.into(),
            value: u64::try_from(usize::from(rows)).unwrap_or(u64::MAX).into(),
        };
        self.instruments.leave(
            start,
            &[
                count(StoreCount::RowsIn, packed.rows),
                count(StoreCount::RowsOut, remapped.rows),
            ],
        );
        remapped
    }
}
