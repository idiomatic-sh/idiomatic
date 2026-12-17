//! Population storage (`Population`) and its materialized table form (`MaterializedTable`).

use crate::tables::concepts::kept_indexes::types::KeptIndexes;
use crate::tables::concepts::packed_table::types::HomeFile;
use crate::tables::concepts::worker_room::types::{PieceBlock, RoomStamp};
use rustc_hash::FxHashMap;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::KeyReach;
use ryo_table::table::types::RowCount;
use ryo_table::table::types::RowNumber;
use std::cell::OnceCell;
use std::rc::Rc;

/// Stable domain identifier distinguishing assembled populations without pointer identity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PopulationId(pub RoomStamp);

/// Index into `Population::pieces`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PieceIndex(pub usize);

/// Pieces belonging to one `HomeFile`, storing the common single-piece case inline without a `Vec`.
#[derive(Debug)]
pub(crate) enum HomePieces {
    /// One piece belongs to this home file (common case: zero inner heap allocation).
    One(PieceIndex),
    /// Multiple pieces share this home file.
    Many(Vec<PieceIndex>),
}

/// Whether two piece blocks hold identical rows and home metadata.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PieceMatch {
    /// Both pieces have identical shape, length, home, and decoded cells.
    Equal,
    /// Pieces differ in metadata or at least one cell.
    Different,
}

/// Selected piece indices for a keyed probe over a `Population`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PieceSelection<'a> {
    /// Every piece in `pop.pieces` must be consulted.
    All,
    /// Exactly one piece can contain the key.
    One(PieceIndex),
    /// Only the listed indices in `pop.pieces` can contain the key.
    Slice(&'a [PieceIndex]),
}

/// Lazily materialized whole table backing full-table reads of a `Population`.
#[derive(Debug)]
pub struct MaterializedTable {
    /// Contiguous run-namespace columns assembled from all pieces.
    pub(crate) columns: Vec<Vec<CellWord>>,
    /// Total number of materialized rows.
    pub(crate) rows: RowCount,
    /// Lazy per-column row indexes over the materialized table.
    pub(crate) indexes: KeptIndexes,
}

/// Ordered packed pieces from one or more files read in place as one table.
#[derive(Debug)]
pub struct Population {
    /// Stable domain identifier for fast same-population equality checks.
    pub(crate) id: PopulationId,
    /// Step's prepared shape (used for `width` / `kind` even when empty).
    pub(crate) shape: Shape,
    /// Original provider schema when at least one piece (even empty) was supplied; `None` for zero pieces.
    pub(crate) original_schema: Option<Shape>,
    /// Non-empty piece blocks in admission/file order.
    pub(crate) pieces: Vec<Rc<PieceBlock>>,
    /// Total rows across all non-empty pieces.
    pub(crate) rows: RowCount,
    /// Map from home file ordinal to indices in `pieces`, built on first keyed file-piece probe.
    pub(crate) by_file: OnceCell<FxHashMap<HomeFile, HomePieces>>,
    /// Starting global row offset for each piece, built on first `matching_rows`.
    pub(crate) offsets: OnceCell<Vec<RowNumber>>,
    /// Per-column cache of whether a `File` column stays local to each piece's home or `NULL`.
    pub(crate) local_files: OnceCell<Vec<KeyReach>>,
    /// Whole materialized table built once on first full-table read or whole-table `rows_of`.
    pub(crate) materialized: OnceCell<MaterializedTable>,
}
