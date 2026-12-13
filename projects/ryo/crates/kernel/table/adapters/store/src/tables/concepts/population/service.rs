//! Population assembly, equality, piece routing, full materialization and keyed matching via `PopulationService`.

use super::interface::Populations;
use super::types::{
    HomePieces, MaterializedTable, PieceIndex, PieceMatch, PieceSelection, Population, PopulationId,
};
use crate::tables::concepts::kept_indexes::interface::Indexes;
use crate::tables::concepts::worker_room::interface::RowMeasurement as _;

use crate::tables::concepts::packed_table::types::{HomeFile, PackedTable};
use crate::tables::concepts::packed_words::service as words_service;
use crate::tables::concepts::packed_words::types::Words;
use crate::tables::concepts::worker_room::interface::WorkerRooms;

use crate::tables::concepts::worker_room::types::PieceBlock;
use crate::tables::constants::{NODE_FILE_SHIFT, NULL, NULL_WORD};
use crate::tables::types::StorePoint;
use instrumentation::Instruments;
use rustc_hash::FxHashMap;
use ryo_table::table::service::columns;
use ryo_table::{
    CellKind, CellWord, ColumnNumber, Count, KeyReach, PopulationEquality, RowCount, RowHit,
    RowNumber, Shape, TableError,
};
use std::cell::OnceCell;
use std::rc::Rc;

/// Population operations bound to one worker's room and index services.
#[derive(Debug)]
pub struct PopulationService<I, R, X> {
    /// Worker room service resolving canonical piece blocks, postings, and measurements.
    rooms: Rc<R>,
    /// Index service allocating lazy column indexes for materialized tables.
    indexes: Rc<X>,
    /// Recorder for full materialization.
    instruments: I,
}

impl<I: Instruments, R, X> PopulationService<I, R, X> {
    /// Constructs a population service from its composed worker room and index services.
    #[must_use = "discarding the population service drops its room and index handles"]
    pub(crate) const fn new(rooms: Rc<R>, indexes: Rc<X>, instruments: I) -> Self {
        Self {
            rooms,
            indexes,
            instruments,
        }
    }
    /// Searches one piece at `piece_idx`, translating local rows by `offsets[piece_idx]`.
    fn find_in_indexed_piece(
        &self,
        pop: &Population,
        offsets: &[RowNumber],
        piece_idx: PieceIndex,
        column: ColumnNumber,
        key: CellWord,
        hit: &mut impl FnMut(RowNumber) -> RowHit,
    ) -> RowHit
    where
        R: WorkerRooms<I>,
    {
        let (Some(piece), Some(base)) = (
            pop.pieces.get(piece_idx.0),
            offsets.get(piece_idx.0).copied().map(u32::from),
        ) else {
            return RowHit::Miss;
        };
        self.rooms.find_in_piece(piece, column, key, |local_row| {
            base.checked_add(u32::from(local_row))
                .map_or(RowHit::Miss, |global| hit(RowNumber::from(global)))
        })
    }
}

impl<I: Instruments, R: WorkerRooms<I>, X: Indexes> Populations for PopulationService<I, R, X> {
    /// Assembles a `Population` from ordered `PackedTable` pieces against `prepared_shape`.
    ///
    /// # Errors
    ///
    /// Returns `ProviderShapesDiffer` if any piece disagrees with the first piece (including empty pieces),
    /// `TooManyRows` if checked `usize` addition overflows, or `ShapesDiffer` if the established provider
    /// schema disagrees with `prepared_shape`.
    fn assemble(
        &self,
        prepared_shape: &Shape,
        pieces: &[&PackedTable],
    ) -> Result<Population, TableError> {
        let mut established: Option<Shape> = None;
        let mut nonempty = Vec::new();
        let mut total_rows = 0_usize;

        for packed in pieces {
            match &established {
                None => established = Some(packed.shape().clone()),
                Some(existing) if existing != packed.shape() => {
                    return Err(TableError::ProviderShapesDiffer {
                        existing: existing.clone(),
                        incoming: packed.shape().clone(),
                    });
                }
                Some(_) => {}
            }
            let piece_rows = usize::from(packed.row_count());
            if piece_rows != 0 {
                total_rows = total_rows
                    .checked_add(piece_rows)
                    .ok_or(TableError::TooManyRows)?;
                nonempty.push(self.rooms.piece_block(packed));
            }
        }

        if let Some(provider_shape) = &established
            && provider_shape != prepared_shape
        {
            return Err(TableError::ShapesDiffer);
        }

        let id = PopulationId(self.rooms.next_stamp());
        Ok(Population {
            id,
            shape: prepared_shape.clone(),
            original_schema: established,
            pieces: nonempty,
            rows: RowCount::from(total_rows),
            by_file: OnceCell::new(),
            offsets: OnceCell::new(),
            local_files: OnceCell::new(),
            materialized: OnceCell::new(),
        })
    }

    /// Walks matching rows across the selected pieces in global row order, stopping at the first `Hit`.
    fn find_in_population(
        &self,
        pop: &Population,
        column: ColumnNumber,
        key: CellWord,
        mut hit: impl FnMut(RowNumber) -> RowHit,
    ) -> RowHit {
        let offsets = piece_offsets(pop);
        match matching_piece_indices(pop, column, key) {
            PieceSelection::All => {
                for index in 0..pop.pieces.len() {
                    if self.find_in_indexed_piece(
                        pop,
                        offsets,
                        PieceIndex(index),
                        column,
                        key,
                        &mut hit,
                    ) == RowHit::Hit
                    {
                        return RowHit::Hit;
                    }
                }
            }
            PieceSelection::One(piece_idx) => {
                return self.find_in_indexed_piece(pop, offsets, piece_idx, column, key, &mut hit);
            }
            PieceSelection::Slice(indices) => {
                for &piece_idx in indices {
                    if self.find_in_indexed_piece(pop, offsets, piece_idx, column, key, &mut hit)
                        == RowHit::Hit
                    {
                        return RowHit::Hit;
                    }
                }
            }
        }
        RowHit::Miss
    }

    /// Fills `into` with global matching row ordinals in file order through piece postings (clears `into` first).
    fn matching_rows(
        &self,
        pop: &Population,
        column: ColumnNumber,
        key: CellWord,
        into: &mut Vec<RowNumber>,
    ) {
        into.clear();
        let _hit: RowHit = self.find_in_population(pop, column, key, |row| {
            into.push(row);
            RowHit::Miss
        });
    }

    /// Lazily materializes the whole population into contiguous retained columns once.
    fn materialize<'a>(&self, pop: &'a Population) -> &'a MaterializedTable {
        pop.materialized.get_or_init(|| {
            let start = self.instruments.enter(StorePoint::PopulationFull.into());
            let width = columns(&pop.shape).len();
            let row_len = usize::from(pop.rows);
            let mut out_cols: Vec<Vec<CellWord>> =
                core::iter::repeat_with(|| Vec::with_capacity(row_len))
                    .take(width)
                    .collect();
            for piece in &pop.pieces {
                for (col_words, dst) in piece.columns.iter().zip(out_cols.iter_mut()) {
                    words_service::append(&col_words.words, piece.rows, dst);
                }
            }
            self.instruments.leave_rows(start, pop.rows, pop.rows);
            MaterializedTable {
                columns: out_cols,
                rows: pop.rows,
                indexes: self.indexes.new_kept(Count::from(width)),
            }
        })
    }
}

/// Checks whether a key of `column` addresses only its own file's pieces (`FilePieces`) or all pieces.
#[must_use = "discarding the reach decision loses piece-pruning eligibility"]
pub(crate) fn reach(pop: &Population, column: ColumnNumber) -> KeyReach {
    let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
    let declared = columns(&pop.shape);
    let Some(col_decl) = declared.get(col_idx) else {
        return KeyReach::EveryPiece;
    };
    if pop.original_schema.is_none() && pop.pieces.is_empty() {
        return match col_decl.kind {
            CellKind::Node | CellKind::File => KeyReach::FilePieces,
            CellKind::Symbol | CellKind::Span | CellKind::Number | CellKind::Flag => {
                KeyReach::EveryPiece
            }
        };
    }
    match col_decl.kind {
        CellKind::Node => KeyReach::FilePieces,
        CellKind::File => {
            let flags = pop.local_files.get_or_init(|| {
                declared
                    .iter()
                    .enumerate()
                    .map(|(idx, decl)| {
                        let is_local = decl.kind == CellKind::File
                            && pop.pieces.iter().all(|piece| {
                                piece.columns.get(idx).is_some_and(|stored| {
                                    let home_word = CellWord::from(u64::from(piece.home.0));
                                    matches!(
                                        &stored.words,
                                        Words::Constant(value)
                                            if *value == home_word || *value == NULL_WORD
                                    )
                                })
                            });
                        if is_local {
                            KeyReach::FilePieces
                        } else {
                            KeyReach::EveryPiece
                        }
                    })
                    .collect()
            });
            flags.get(col_idx).copied().unwrap_or(KeyReach::EveryPiece)
        }
        CellKind::Symbol | CellKind::Span | CellKind::Number | CellKind::Flag => {
            KeyReach::EveryPiece
        }
    }
}

/// Returns the indices of pieces in `pop.pieces` that could contain `key` in `column`.
#[must_use = "discarding piece selection drops the keyed routing result"]
pub(crate) fn matching_piece_indices(
    pop: &Population,
    column: ColumnNumber,
    key: CellWord,
) -> PieceSelection<'_> {
    let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
    if u64::from(key) == NULL || reach(pop, column) == KeyReach::EveryPiece {
        return PieceSelection::All;
    }
    let Some(decl) = columns(&pop.shape).get(col_idx) else {
        return PieceSelection::All;
    };
    let homes = pop.by_file.get_or_init(|| {
        let mut map = FxHashMap::<HomeFile, HomePieces>::default();
        for (index, piece) in pop.pieces.iter().enumerate() {
            let piece_idx = PieceIndex(index);
            let _entry = map
                .entry(piece.home)
                .and_modify(|existing| match existing {
                    HomePieces::One(first) => {
                        *existing = HomePieces::Many(vec![*first, piece_idx]);
                    }
                    HomePieces::Many(list) => list.push(piece_idx),
                })
                .or_insert(HomePieces::One(piece_idx));
        }
        map
    });
    let raw = u64::from(key);
    let file_word = if decl.kind == CellKind::Node {
        raw >> NODE_FILE_SHIFT
    } else {
        raw
    };
    let Ok(file_id) = u32::try_from(file_word) else {
        return PieceSelection::Slice(&[]);
    };
    match homes.get(&HomeFile(file_id)) {
        Some(HomePieces::One(piece_idx)) => PieceSelection::One(*piece_idx),
        Some(HomePieces::Many(indices)) => PieceSelection::Slice(indices.as_slice()),
        None => PieceSelection::Slice(&[]),
    }
}

/// Compares two populations by stable ID, schema presence/content, row count, ordered nonempty pieces and cell values.
#[must_use = "discarding the equality check ignores whether populations match"]
pub(crate) fn same_population(left: &Population, right: &Population) -> PopulationEquality {
    if left.id == right.id {
        return PopulationEquality::Same;
    }
    if left.rows != right.rows
        || left.original_schema != right.original_schema
        || left.pieces.len() != right.pieces.len()
    {
        return PopulationEquality::Different;
    }
    let all_equal = left
        .pieces
        .iter()
        .zip(right.pieces.iter())
        .all(|(left_piece, right_piece)| same_piece(left_piece, right_piece) == PieceMatch::Equal);
    if all_equal {
        PopulationEquality::Same
    } else {
        PopulationEquality::Different
    }
}

/// Compares two piece blocks by length, home, stable `PackedId`, column `WordsId`, then cell values.
fn same_piece(left: &PieceBlock, right: &PieceBlock) -> PieceMatch {
    if left.rows != right.rows || left.home != right.home {
        return PieceMatch::Different;
    }
    if left.packed_id == right.packed_id {
        return PieceMatch::Equal;
    }
    if left.columns.len() != right.columns.len() {
        return PieceMatch::Different;
    }
    let row_len = usize::from(left.rows);
    let same_cells = left
        .columns
        .iter()
        .zip(right.columns.iter())
        .all(|(left_col, right_col)| {
            if left_col.id == right_col.id {
                return true;
            }
            match (&left_col.words, &right_col.words) {
                (Words::Constant(left_word), Words::Constant(right_word)) => {
                    left_word == right_word
                }
                (Words::Sequence(left_base), Words::Sequence(right_base)) => {
                    left_base == right_base
                }
                _ => (0..row_len).all(|row| {
                    let ord = RowNumber::from(u32::try_from(row).unwrap_or(u32::MAX));
                    words_service::at(&left_col.words, ord)
                        == words_service::at(&right_col.words, ord)
                }),
            }
        });
    if same_cells {
        PieceMatch::Equal
    } else {
        PieceMatch::Different
    }
}

/// Computes or returns cached starting global row offsets for each piece.
pub(crate) fn piece_offsets(pop: &Population) -> &[RowNumber] {
    pop.offsets.get_or_init(|| {
        let mut cursor = 0_u32;
        pop.pieces
            .iter()
            .map(|piece| {
                let offset = RowNumber::from(cursor);
                let piece_len = u32::try_from(usize::from(piece.rows)).unwrap_or(u32::MAX);
                cursor = cursor.saturating_add(piece_len);
                offset
            })
            .collect()
    })
}
