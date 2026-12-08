//! An independent receiver records which column representations the worker supplies.
use crate::worker_transfer::CarryNumbers;
use ryo_table::{
    CellKind, CellWord, ColumnNumber, ColumnRead, Count, PackTables, PackedColumn, RowCount,
    RowNumber, StoredRead, TableColumns, TableError,
};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Payload {
    Constant(CellWord),
    Cells(Arc<Vec<CellWord>>),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Sample {
    pub(crate) columns: Arc<[(CellKind, Payload)]>,
    rows: usize,
    pub(crate) home: CellWord,
}

impl StoredRead for Sample {
    fn width(&self) -> Count {
        self.columns.len().into()
    }
    fn kind(&self, column: ColumnNumber) -> CellKind {
        self.columns[u32::from(column) as usize].0
    }
    fn rows(&self) -> RowCount {
        self.rows.into()
    }
    fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord {
        self.column(column).at(row)
    }
}

impl StoredRead for &Sample {
    fn width(&self) -> Count {
        (*self).width()
    }
    fn kind(&self, column: ColumnNumber) -> CellKind {
        (*self).kind(column)
    }
    fn rows(&self) -> RowCount {
        (*self).rows()
    }
    fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord {
        (*self).cell(row, column)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Cursor<'a>(&'a Payload);
impl ColumnRead for Cursor<'_> {
    fn at(&self, row: RowNumber) -> CellWord {
        match self.0 {
            Payload::Constant(word) => *word,
            Payload::Cells(cells) => cells[u32::from(row) as usize],
        }
    }
}

impl TableColumns for &Sample {
    type Cursor<'c>
        = Cursor<'c>
    where
        Self: 'c;
    fn column(&self, column: ColumnNumber) -> Cursor<'_> {
        Cursor(&self.columns[u32::from(column) as usize].1)
    }
}

#[derive(Default)]
pub(crate) struct CountingStore {
    pub(crate) blocks: usize,
}
impl PackTables for CountingStore {
    type Table = Sample;
    type Packed = Sample;
    fn columns<'t>(&self, table: &'t Sample) -> impl TableColumns + Copy + 't + use<'t>
    where
        Self: 't,
    {
        table
    }
    fn pack(
        &mut self,
        table: &Sample,
        origin: CellWord,
        columns: impl IntoIterator<Item = PackedColumn, IntoIter: ExactSizeIterator>,
    ) -> Result<Sample, TableError> {
        let mut columns = columns.into_iter();
        let width = table.columns.len();
        if table.rows == 0 {
            for ordinal in 0..width {
                let column = columns.next().ok_or_else(|| TableError::WrongColumnCount {
                    filled: ordinal.into(),
                    shape: width.into(),
                })?;
                if let PackedColumn::Translated(words) = column
                    && !words.is_empty()
                {
                    return Err(TableError::UnequalColumnLengths);
                }
            }
            check_remaining_columns(columns, width)?;
            let mut empty = table.clone();
            empty.home = origin;
            self.blocks += 1;
            return Ok(empty);
        }
        let mut payload = Vec::with_capacity(width);
        for (ordinal, (kind, original)) in table.columns.iter().enumerate() {
            let input = columns.next().ok_or_else(|| TableError::WrongColumnCount {
                filled: ordinal.into(),
                shape: width.into(),
            })?;
            let cells = match input {
                PackedColumn::Constant(word) => Payload::Constant(word),
                PackedColumn::Translated(words) if words.len() == table.rows => {
                    let first = words[0];
                    if words.iter().all(|&word| word == first) {
                        Payload::Constant(first)
                    } else {
                        Payload::Cells(Arc::new(words))
                    }
                }
                PackedColumn::Translated(_) => return Err(TableError::UnequalColumnLengths),
                PackedColumn::Original => original.clone(),
            };
            payload.push((*kind, cells));
        }
        check_remaining_columns(columns, width)?;
        self.blocks += 1;
        Ok(Sample {
            columns: payload.into(),
            rows: table.rows,
            home: origin,
        })
    }
}

/// Refuse excess descriptors even if an iterator misstated its size hint.
fn check_remaining_columns(
    columns: impl Iterator<Item = PackedColumn>,
    width: usize,
) -> Result<(), TableError> {
    let extra = columns.count();
    if extra == 0 {
        return Ok(());
    }
    Err(TableError::WrongColumnCount {
        filled: (width + extra).into(),
        shape: width.into(),
    })
}

pub(crate) fn rows(kinds: &[CellKind], input: &[&[u64]]) -> Sample {
    let columns = kinds
        .iter()
        .enumerate()
        .map(|(i, &kind)| {
            (
                kind,
                Payload::Cells(Arc::new(input.iter().map(|row| row[i].into()).collect())),
            )
        })
        .collect();
    Sample {
        columns,
        rows: input.len(),
        home: 0.into(),
    }
}

pub(crate) fn written(kinds: &[CellKind], count: usize) -> Sample {
    let cells = Arc::new((0..count).map(|row| CellWord::from(row as u64)).collect());
    Sample {
        columns: kinds
            .iter()
            .map(|kind| (*kind, Payload::Cells(Arc::clone(&cells))))
            .collect(),
        rows: count,
        home: 0.into(),
    }
}

pub(crate) fn assert_rows(read: &Sample, expected: &[&[u64]]) {
    assert_eq!(usize::from(read.rows()), expected.len());
    for (row, cells) in expected.iter().enumerate() {
        assert_eq!(usize::from(read.width()), cells.len());
        for (col, expected) in cells.iter().enumerate() {
            assert_eq!(
                read.cell((row as u32).into(), (col as u32).into()),
                (*expected).into()
            );
        }
    }
}

/// One source can produce multiple tables; destination identities persist across sources.
pub(crate) struct NamedNumbers<'a> {
    /// Source file paths in local ordinal order.
    pub(crate) paths: &'a [&'static str],
    /// Source symbol spellings in local ordinal order.
    pub(crate) spellings: &'a [&'static str],
    /// Paths already admitted in destination order.
    pub(crate) files: &'a mut Vec<&'static str>,
    /// Symbols already admitted in destination order.
    pub(crate) words: &'a mut Vec<&'static str>,
}

impl NamedNumbers<'_> {
    /// Resolve the source ordinal by name and reuse the first destination id.
    fn intern(
        id: CellWord,
        source: &[&'static str],
        destination: &mut Vec<&'static str>,
    ) -> Option<CellWord> {
        let name = *source.get(usize::try_from(u64::from(id)).ok()?)?;
        let ordinal = destination
            .iter()
            .position(|&entry| entry == name)
            .unwrap_or_else(|| {
                let ordinal = destination.len();
                destination.push(name);
                ordinal
            });
        Some(u64::try_from(ordinal).ok()?.into())
    }
}
impl CarryNumbers for NamedNumbers<'_> {
    fn file(&mut self, file: CellWord) -> Result<CellWord, TableError> {
        Self::intern(file, self.paths, self.files).ok_or(TableError::UnboundFile { file })
    }
    fn word(&mut self, word: CellWord) -> Result<CellWord, TableError> {
        Self::intern(word, self.spellings, self.words).ok_or(TableError::UnboundWord { word })
    }
}

/// A source mapper with independently assigned destination ids.
#[derive(Default)]
pub(crate) struct Numbers {
    /// File ordinals presented to the mapper.
    pub files: usize,
    /// Symbol ordinals presented to the mapper.
    pub words: usize,
}
impl CarryNumbers for Numbers {
    fn file(&mut self, file: CellWord) -> Result<CellWord, TableError> {
        self.files += 1;
        match u64::from(file) {
            0..=9 => Ok((u64::from(file) + 2).into()),
            _ => Err(TableError::UnboundFile { file }),
        }
    }
    fn word(&mut self, word: CellWord) -> Result<CellWord, TableError> {
        self.words += 1;
        match u64::from(word) {
            0..=9 => Ok((u64::from(word) + 4).into()),
            17 => Err(TableError::MissingPublicNull),
            _ => Err(TableError::UnboundWord { word }),
        }
    }
}

/// Report the expected size and deliberately yield a different number of descriptors.
struct WrongSize {
    reported: usize,
    remaining: usize,
}

impl Iterator for WrongSize {
    type Item = PackedColumn;

    fn next(&mut self) -> Option<PackedColumn> {
        self.remaining = self.remaining.checked_sub(1)?;
        Some(PackedColumn::Original)
    }
}

impl ExactSizeIterator for WrongSize {
    fn len(&self) -> usize {
        self.reported
    }
}

/// Check both empty and populated schemas against the actual stream length.
pub(crate) fn assert_actual_descriptor_count(store: &mut CountingStore) {
    for rows in [0, 1] {
        let source = written(&[CellKind::Number; 2], rows);
        for yielded in [1, 3] {
            let columns = WrongSize {
                reported: 2,
                remaining: yielded,
            };
            let accepted = store.blocks;
            assert_eq!(
                store.pack(&source, 0.into(), columns),
                Err(TableError::WrongColumnCount {
                    filled: yielded.into(),
                    shape: 2usize.into(),
                })
            );
            assert_eq!(accepted, store.blocks);
        }
    }
}
