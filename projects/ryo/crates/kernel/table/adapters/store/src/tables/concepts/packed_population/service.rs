//! Population assembly, equality, piece routing, full materialization and keyed matching via `PackedPopulationService`.

use super::types::{
    HomePieces, MaterializedTable, PieceIndex, PieceMatch, PieceSelection, Population, PopulationId,
};
use crate::tables::concepts::kept_indexes::interface::KeptIndexesServicePort;
use crate::tables::concepts::packed_table::types::{HomeFile, PackedTable};
use crate::tables::concepts::packed_words::types::PackedCell;
use crate::tables::concepts::packed_words::types::PackedPrefix;
use crate::tables::concepts::packed_words::types::Words;
use crate::tables::concepts::worker_room::interface::WorkerRoomServicePort;
use crate::tables::concepts::worker_room::types::{PieceBlock, RoomSpan};
use crate::tables::constants::{NODE_FILE_SHIFT, NULL, NULL_WORD};
use crate::tables::types::StorePoint;
use instrumentation::Instruments;
use rustc_hash::FxHashMap;
use ryo_table::table::types::TableOrdinal;

use ryo_table::table::errors::TableError;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::Count;
use ryo_table::table::types::KeyReach;
use ryo_table::table::types::PopulationEquality;
use ryo_table::table::types::RowCount;
use ryo_table::table::types::RowNumber;
use std::cell::OnceCell;
use std::rc::Rc;

use super::interface::PackedPopulationServicePort;
use ryo_table::table::types::RowBuffer;

/// Route lookups over a collection of packed files.
pub(super) struct PackedPopulationService<I, R, X>
where
    I: Instruments,
    R: WorkerRoomServicePort<Start = RoomSpan<I>>,
    X: KeptIndexesServicePort,
{
    /// Injected rooms.
    rooms: Rc<R>,
    /// Injected indexes.
    indexes: Rc<X>,
    /// Injected instruments.
    instruments: I,
}
impl<I, R, X> PackedPopulationService<I, R, X>
where
    I: Instruments,
    R: WorkerRoomServicePort<Start = RoomSpan<I>>,
    X: KeptIndexesServicePort,
{
    /// Retain this worker's configured inputs.
    pub(super) fn new(rooms: Rc<R>, indexes: Rc<X>, instruments: I) -> Self {
        Self {
            rooms,
            indexes,
            instruments,
        }
    }
}
impl<I, R, X> PackedPopulationServicePort for PackedPopulationService<I, R, X>
where
    I: Instruments,
    R: WorkerRoomServicePort<Start = RoomSpan<I>>,
    X: KeptIndexesServicePort,
{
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
                None => established = Some(packed.shape.clone()),
                Some(existing) if existing != &packed.shape => {
                    return Err(TableError::ProviderShapesDiffer {
                        existing: existing.clone(),
                        incoming: packed.shape.clone(),
                    });
                }
                Some(_) => {}
            }
            let piece_rows = usize::from(packed.rows);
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

    fn find_in_population<'a>(
        &'a self,
        pop: &'a Population,
        column: ColumnNumber,
        key: CellWord,
    ) -> impl Iterator<Item = RowNumber> + 'a {
        let offsets = piece_offsets(pop);
        let selection = matching_piece_indices(pop, column, key);
        let count = match selection {
            PieceSelection::All => pop.pieces.len(),
            PieceSelection::One(_) => 1,
            PieceSelection::Slice(indices) => indices.len(),
        };
        (0..count)
            .filter_map(move |pos| {
                let i = match selection {
                    PieceSelection::All => pos,
                    PieceSelection::One(index) => index.0,
                    PieceSelection::Slice(indices) => indices.get(pos)?.0,
                };
                Some((pop.pieces.get(i)?, u32::from(*offsets.get(i)?)))
            })
            .flat_map(move |(piece, base)| {
                self.rooms
                    .find_in_piece(piece, column, key)
                    .filter_map(move |row| base.checked_add(u32::from(row)).map(RowNumber::from))
            })
    }
    fn matching_rows(
        &self,
        pop: &Population,
        column: ColumnNumber,
        key: CellWord,
        into: &mut RowBuffer,
    ) {
        into.0.clear();
        into.0.extend(self.find_in_population(pop, column, key));
    }
    fn materialize<'a>(&self, pop: &'a Population) -> &'a MaterializedTable {
        pop.materialized.get_or_init(|| {
            let start = RoomSpan(self.instruments.enter(StorePoint::PopulationFull.into()));
            let width = pop.shape.as_ref().len();
            let row_len = usize::from(pop.rows);
            let mut out_cols: Vec<Vec<CellWord>> =
                core::iter::repeat_with(|| Vec::with_capacity(row_len))
                    .take(width)
                    .collect();
            for piece in &pop.pieces {
                for (col_words, dst) in piece.columns.iter().zip(out_cols.iter_mut()) {
                    dst.extend([PackedPrefix(&col_words.words, piece.rows)]);
                }
            }
            self.rooms.leave_rows(start, pop.rows, pop.rows);
            MaterializedTable {
                columns: out_cols,
                rows: pop.rows,
                indexes: self.indexes.new_kept(Count::from(width)),
            }
        })
    }
    fn reach(&self, pop: &Population, column: ColumnNumber) -> KeyReach {
        reach(pop, column)
    }
    fn matching_piece_indices<'a>(
        &self,
        pop: &'a Population,
        column: ColumnNumber,
        key: CellWord,
    ) -> PieceSelection<'a> {
        matching_piece_indices(pop, column, key)
    }
    fn same_population(&self, left: &Population, right: &Population) -> PopulationEquality {
        same_population(left, right)
    }
    fn piece_offsets<'a>(&self, pop: &'a Population) -> &'a [RowNumber] {
        piece_offsets(pop)
    }
}

/// Checks whether a key of `column` addresses only its own file's pieces (`FilePieces`) or all pieces.
#[must_use = "discarding the reach decision loses piece-pruning eligibility"]
fn reach(pop: &Population, column: ColumnNumber) -> KeyReach {
    let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
    let declared = pop.shape.as_ref();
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
fn matching_piece_indices(
    pop: &Population,
    column: ColumnNumber,
    key: CellWord,
) -> PieceSelection<'_> {
    let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
    if u64::from(key) == NULL || reach(pop, column) == KeyReach::EveryPiece {
        return PieceSelection::All;
    }
    let Some(decl) = pop.shape.as_ref().get(col_idx) else {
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
fn same_population(left: &Population, right: &Population) -> PopulationEquality {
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
                    let ord = RowNumber::from(TableOrdinal::from_index(row).0);
                    CellWord::from(PackedCell(&left_col.words, ord))
                        == CellWord::from(PackedCell(&right_col.words, ord))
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
fn piece_offsets(pop: &Population) -> &[RowNumber] {
    pop.offsets.get_or_init(|| {
        let mut cursor = 0_u32;
        pop.pieces
            .iter()
            .map(|piece| {
                let offset = RowNumber::from(cursor);
                let piece_len = TableOrdinal::from_index(usize::from(piece.rows)).0;
                cursor = cursor.saturating_add(piece_len);
                offset
            })
            .collect()
    })
}
