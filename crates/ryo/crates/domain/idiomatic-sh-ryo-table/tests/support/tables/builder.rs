use super::super::table_read::fake::LocalTable;
use super::fake::CountingStore;
use crate::subject::table::service as table;
use crate::subject::{
    CarryNumbers, CellKind, CellWord, ColumnNumber, Half, Shape, ShapeColumn, StoredRead,
    TableError, TableFill, TableWrite as _, Tables, WordMap, WordRenumbering,
};
use std::rc::Rc;

/// Fixture ordinal that fits a table's typed row or column.
pub(crate) fn ord(index: usize) -> u32 {
    u32::try_from(index).expect("fixture ordinal")
}
/// Only test fixture columns receive generated names.
pub(crate) fn shape(kinds: &[CellKind]) -> Shape {
    Shape::from(
        kinds
            .iter()
            .enumerate()
            .map(|(index, &kind)| ShapeColumn {
                name: format!("c{index}").into(),
                kind,
            })
            .collect::<Vec<_>>(),
    )
}
/// Build concrete words from the sample.
pub(crate) fn numbers(raw: &[u64]) -> Vec<CellWord> {
    raw.iter().copied().map(CellWord::from).collect()
}
/// Write a numbered first column for allocation checks.
pub(crate) fn written(store: &mut CountingStore, schema: &Shape, count: usize) -> Rc<LocalTable> {
    let mut writer = store.write(schema, count.into());
    let mut row = vec![CellWord::default(); table::columns(schema).len()];
    for index in 0..count {
        row.fill(u64::from(ord(index)).into());
        writer.row(&row);
    }
    writer.finish()
}
/// Write exactly the supplied logical rows.
pub(crate) fn rows(store: &mut CountingStore, schema: &Shape, input: &[&[u64]]) -> Rc<LocalTable> {
    let mut writer = store.write(schema, input.len().into());
    for row in input {
        writer.row(&numbers(row));
    }
    writer.finish()
}
/// Transfer whole columns through a fresh filler.
pub(crate) fn fill(
    store: &mut CountingStore,
    schema: &Shape,
    cols: &[Vec<CellWord>],
) -> Result<Rc<LocalTable>, TableError> {
    let mut writer = store.write_filled(schema, cols.first().map_or(0, Vec::len).into());
    for col in cols {
        let mut data = TableFill::take(&mut writer);
        data.extend_from_slice(col);
        TableFill::column(&mut writer, data);
    }
    store.filled(writer)
}
/// Read and compare the whole table through the port.
pub(crate) fn assert_rows(read: &impl StoredRead, expected: &[&[u64]]) {
    assert_eq!(usize::from(read.rows()), expected.len(), "row count");
    for (ri, row) in expected.iter().enumerate() {
        assert_eq!(usize::from(read.width()), row.len(), "logical width");
        for (ci, &word) in row.iter().enumerate() {
            assert_eq!(
                read.cell(ord(ri).into(), ord(ci).into()),
                word.into(),
                "cell ({ri},{ci})"
            );
        }
    }
}
/// Simple run dictionary containing base, own, reserved and absent ids.
pub(crate) fn dictionary() -> WordMap {
    let mut reserved = table::reserved_words(999.into());
    table::reserve(&mut reserved, 0xffff_0017.into(), 88.into());
    let mut map = table::word_map(WordRenumbering(&[11, 22, 33].map(Half::from)), reserved);
    table::own(&mut map, 3.into(), 77.into());
    map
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
/// Create one real packed piece from a sample.
pub(crate) fn piece(
    store: &mut CountingStore,
    schema: &Shape,
    home: u64,
    sample: &[&[u64]],
) -> <CountingStore as Tables>::Packed {
    let table = rows(store, schema, sample);
    let kept: Vec<_> = (0..ord(table::columns(schema).len()))
        .map(ColumnNumber::from)
        .collect();
    store
        .pack(&table, home.into(), &kept, &mut Numbers::default())
        .expect("fixture carry")
}
