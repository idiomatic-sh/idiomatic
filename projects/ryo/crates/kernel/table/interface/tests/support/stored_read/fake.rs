//! Sendable blocks and located answer rows for the local table fixture.

use crate::subject::{
    row_lookup::types::ColumnIndex, stored_read::interface::StoredReadServicePort,
    table::errors::TableError, table::schema::Shape, table::types::AnswerLocation,
    table::types::CellKind, table::types::CellWord, table::types::ColumnNumber,
    table::types::Count, table::types::FileRenumbering, table::types::PackedColumn,
    table::types::RowCount, table::types::RowNumber, table::types::WordRenumbering,
};
use std::sync::{Arc, OnceLock};

/// A cheaply cloned packed block.
#[derive(Debug, Clone)]
pub(crate) struct CountingPacked(pub Arc<Block>);
/// Payload for one crossing.
#[derive(Debug)]
pub(crate) struct Block {
    /// Original schema.
    pub shape: Shape,
    /// Mapped source file.
    pub home: CellWord,
    /// Row count independent of shape width.
    pub rows: usize,
    /// Packed columns, including scalar constants.
    pub payload: Vec<StoredColumn>,
    /// Reusable postings.
    pub indexes: Vec<OnceLock<ColumnIndex>>,
}
/// The forms retained after the source column has been packed.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum StoredColumn {
    /// One repeated value.
    Constant(CellWord),
    /// Consecutive words beginning at the base; no payload.
    Sequence(u64),
    /// Little-endian offsets from the minimum word, using the narrowest adequate width.
    Offsets(u64, usize, Vec<u8>),
    /// Full-width values in the original owned allocation.
    Words(Vec<CellWord>),
}

/// Infer the compact form directly from the input, just as build 139's `Words::pack` does.
/// A full-width input is returned to its caller for direct adoption.
fn compact(cells: impl ExactSizeIterator<Item = CellWord> + Clone) -> PackingChoice {
    let first = cells.clone().next().map_or(NULL, u64::from);
    let mut low = first;
    let mut high = first;
    let mut consecutive = true;
    for (index, cell) in cells.clone().enumerate() {
        let bits = u64::from(cell);
        low = low.min(bits);
        high = high.max(bits);
        consecutive &= u64::try_from(index)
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
        0..=255 => 1,
        256..=65_535 => 2,
        65_536..=4_294_967_295 => 4,
        _ => return PackingChoice::FullWidth,
    };
    let mut offsets = Vec::with_capacity(width * cells.len());
    for cell in cells {
        offsets.extend_from_slice(&(u64::from(cell) - low).to_le_bytes()[..width]);
    }
    PackingChoice::Compact(StoredColumn::Offsets(low, width, offsets))
}

/// The representation selected by the values in a column.
enum PackingChoice {
    /// The compact form already holds its payload.
    Compact(StoredColumn),
    /// The input must remain at cell width.
    FullWidth,
}

impl StoredColumn {
    /// Compact translated words or move their full-width buffer into storage.
    fn owned(words: Vec<CellWord>) -> Self {
        match compact(words.iter().copied()) {
            PackingChoice::Compact(stored) => stored,
            PackingChoice::FullWidth => Self::Words(words),
        }
    }

    /// Decode one word in its original row position.
    fn at(&self, row: usize) -> CellWord {
        match self {
            Self::Constant(word) => *word,
            Self::Sequence(base) => (base + u64::try_from(row).expect("stored ordinal")).into(),
            Self::Offsets(base, width, bytes) => {
                let start = row * width;
                let mut offset = [0; 8];
                offset[..*width].copy_from_slice(&bytes[start..start + width]);
                (base + u64::from_le_bytes(offset)).into()
            }
            Self::Words(words) => words[row],
        }
    }
}
impl PartialEq for CountingPacked {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
            || (self.0.home == other.0.home
                && self.0.shape == other.0.shape
                && self.0.rows == other.0.rows
                && self.0.payload == other.0.payload)
    }
}
impl CountingPacked {
    /// Adopt translated buffers and pack only original columns from the source.
    pub(crate) fn capture(
        rows: usize,
        word_at: impl Fn(usize, usize) -> CellWord,
        shape: &Shape,
        origin: CellWord,
        columns: impl IntoIterator<Item = PackedColumn, IntoIter: ExactSizeIterator>,
    ) -> Result<Self, TableError> {
        let mut columns = columns.into_iter();
        let width = shape.as_ref().len();
        let mut payload = Vec::with_capacity(width);
        for column in 0..width {
            let descriptor = columns.next().ok_or_else(|| TableError::WrongColumnCount {
                filled: column.into(),
                shape: width.into(),
            })?;
            let stored = match descriptor {
                PackedColumn::Original => {
                    let source = (0..rows).map(|row| word_at(row, column));
                    match compact(source.clone()) {
                        PackingChoice::Compact(stored) => stored,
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
        let extra = columns.count();
        if extra > 0 {
            return Err(TableError::WrongColumnCount {
                filled: (width + extra).into(),
                shape: width.into(),
            });
        }
        Ok(Self(Arc::new(Block {
            shape: shape.clone(),
            home: if rows == 0 { 0.into() } else { origin },
            rows,
            payload,
            indexes: shape.as_ref().iter().map(|_| OnceLock::new()).collect(),
        })))
    }
    /// Change transfer ids into the receiving worker's ids.
    pub(crate) fn remap(self, files: FileRenumbering<'_>, words: WordRenumbering<'_>) -> Self {
        let get = |map: &[crate::subject::table::types::Half], index: u64| {
            u64::from(u32::from(
                map[usize::try_from(index).expect("fixture index")],
            ))
        };
        let mut block = Arc::try_unwrap(self.0).expect("exclusive packed block on receipt");
        for (col, data) in block.shape.as_ref().iter().zip(&mut block.payload) {
            if block.rows == 0
                || !matches!(col.kind, CellKind::File | CellKind::Node | CellKind::Symbol)
            {
                continue;
            }
            let map = |word: CellWord| {
                let bits = u64::from(word);
                if bits == NULL {
                    return word;
                }
                match col.kind {
                    CellKind::File => get(files.0, bits),
                    CellKind::Node => {
                        (get(files.0, bits >> 32_i32) << 32_i32) | (bits & u64::from(u32::MAX))
                    }
                    CellKind::Symbol => get(words.0, bits),
                    CellKind::Span | CellKind::Number | CellKind::Flag => bits,
                }
                .into()
            };
            *data = match &*data {
                StoredColumn::Constant(word) => StoredColumn::Constant(map(*word)),
                other @ (StoredColumn::Sequence(_)
                | StoredColumn::Offsets(..)
                | StoredColumn::Words(_)) => {
                    StoredColumn::owned((0..block.rows).map(|row| map(other.at(row))).collect())
                }
            };
        }
        block.home = if block.rows == 0 {
            0
        } else {
            get(files.0, u64::from(block.home))
        }
        .into();
        Self(Arc::new(block))
    }
}
impl StoredReadServicePort for CountingPacked {
    fn width(&self) -> Count {
        self.0.shape.as_ref().len().into()
    }
    fn kind(&self, column: ColumnNumber) -> CellKind {
        self.0.shape.as_ref()[slot(u32::from(column))].kind
    }
    fn rows(&self) -> RowCount {
        self.0.rows.into()
    }
    fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord {
        self.0.payload[slot(u32::from(column))].at(slot(u32::from(row)))
    }
}
/// Each kept row owns its box of payload words and location.
pub(crate) struct CountingAnswers {
    /// Payload columns without coordinates.
    pub shape: Shape,
    /// The writer's boxes in admission order.
    pub data: Vec<(Box<[CellWord]>, AnswerLocation)>,
}
impl StoredReadServicePort for CountingAnswers {
    fn width(&self) -> Count {
        (self.shape.as_ref().len() + 2).into()
    }
    fn kind(&self, column: ColumnNumber) -> CellKind {
        self.shape
            .as_ref()
            .get(slot(u32::from(column)))
            .map_or(CellKind::Number, |left_value| left_value.kind)
    }
    fn rows(&self) -> RowCount {
        self.data.len().into()
    }
    fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord {
        let (words, at) = &self.data[slot(u32::from(row))];
        let column = slot(u32::from(column));
        words.get(column).copied().unwrap_or_else(|| {
            u64::from(u32::from(if column == words.len() {
                at.line
            } else {
                at.column
            }))
            .into()
        })
    }
}

/// Convert a fixture column or row to the table's 32-bit ordinal.
pub(crate) fn ordinal(count: usize) -> u32 {
    u32::try_from(count).expect("fixture fits indexed rows")
}
/// Convert a public ordinal to a fixture offset.
pub(crate) fn slot(count: u32) -> usize {
    usize::try_from(count).expect("ordinal fits address space")
}
/// Raw null word in a carried table.
pub(crate) const NULL: u64 = u64::MAX;
