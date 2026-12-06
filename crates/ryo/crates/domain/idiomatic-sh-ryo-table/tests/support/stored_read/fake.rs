//! Sendable blocks and located answer rows for the local table fixture.

use crate::subject::table::service as table;
use crate::subject::{
    AnswerLocation, CarryNumbers, CellKind, CellWord, ColumnIndex, ColumnNumber, Count,
    FileRenumbering, RowCount, RowNumber, Shape, StoredRead, TableError, WordRenumbering,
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
    /// Retained columns, with absent columns represented by None.
    pub payload: Vec<Option<Vec<CellWord>>>,
    /// Reusable postings.
    pub indexes: Vec<OnceLock<ColumnIndex>>,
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
    /// Map the source cells and home exactly once while capturing the block.
    pub(crate) fn capture(
        rows: usize,
        word_at: impl Fn(usize, usize) -> CellWord,
        shape: &Shape,
        home: CellWord,
        retained: &[ColumnNumber],
        numbers: &mut impl CarryNumbers,
    ) -> Result<Self, TableError> {
        let origin = numbers.file(home)?;
        let mut payload = Vec::with_capacity(table::columns(shape).len());
        for (column, descriptor) in table::columns(shape).iter().enumerate() {
            if !retained.contains(&ordinal(column).into()) {
                payload.push(None);
                continue;
            }
            let mut cells = Vec::with_capacity(rows);
            for row in 0..rows {
                let word = word_at(row, column);
                let bits = u64::from(word);
                let mapped = match descriptor.kind {
                    _ if bits == NULL => word,
                    CellKind::File if word == home => origin,
                    CellKind::File => numbers.file(word)?,
                    CellKind::Symbol => numbers.word(word)?,
                    CellKind::Node => {
                        let at = u32::try_from(bits)
                            .map_err(|_overflow| TableError::UnboundNode { node: word })?;
                        ((u64::from(origin) << 32_i32) | u64::from(at)).into()
                    }
                    CellKind::Span | CellKind::Number | CellKind::Flag => word,
                };
                cells.push(mapped);
            }
            payload.push(Some(cells));
        }
        Ok(Self(Arc::new(Block {
            shape: shape.clone(),
            home: origin,
            rows,
            payload,
            indexes: table::columns(shape)
                .iter()
                .map(|_| OnceLock::new())
                .collect(),
        })))
    }
    /// Change transfer ids into the receiving worker's ids.
    pub(crate) fn remap(self, files: FileRenumbering<'_>, words: WordRenumbering<'_>) -> Self {
        let get = |map: &[crate::subject::Half], index: u64| {
            u64::from(u32::from(
                map[usize::try_from(index).expect("fixture index")],
            ))
        };
        let mut block = Arc::try_unwrap(self.0).expect("exclusive packed block on receipt");
        for (col, data) in table::columns(&block.shape).iter().zip(&mut block.payload) {
            for word in data.iter_mut().flatten() {
                let bits = u64::from(*word);
                if bits == NULL {
                    continue;
                }
                *word = match col.kind {
                    CellKind::File => get(files.0, bits),
                    CellKind::Node => {
                        (get(files.0, bits >> 32_i32) << 32_i32) | (bits & u64::from(u32::MAX))
                    }
                    CellKind::Symbol => get(words.0, bits),
                    CellKind::Span | CellKind::Number | CellKind::Flag => bits,
                }
                .into();
            }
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
impl StoredRead for CountingPacked {
    fn width(&self) -> Count {
        table::columns(&self.0.shape).len().into()
    }
    fn kind(&self, column: ColumnNumber) -> CellKind {
        table::columns(&self.0.shape)[slot(u32::from(column))].kind
    }
    fn rows(&self) -> RowCount {
        self.0.rows.into()
    }
    fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord {
        self.0.payload[slot(u32::from(column))]
            .as_ref()
            .map_or_else(|| NULL.into(), |col| col[slot(u32::from(row))])
    }
}
/// Each kept row owns its box of payload words and location.
pub(crate) struct CountingAnswers {
    /// Payload columns without coordinates.
    pub shape: Shape,
    /// The writer's boxes in admission order.
    pub data: Vec<(Box<[CellWord]>, AnswerLocation)>,
}
impl StoredRead for CountingAnswers {
    fn width(&self) -> Count {
        (table::columns(&self.shape).len() + 2).into()
    }
    fn kind(&self, column: ColumnNumber) -> CellKind {
        table::columns(&self.shape)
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
