//! Build table fixtures and compare their contents through the public ports.
use super::super::table_read::fake::LocalTable;
use super::fake::CountingStore;
use crate::subject::pack_tables::interface::PackTablesServicePort;
use crate::subject::stored_read::interface::StoredReadServicePort;
use crate::subject::table::errors::TableError;
use crate::subject::table::schema::Shape;
use crate::subject::table::types::{
    CellKind, CellWord, Half, PackedColumn, ShapeColumn, WordMap, WordRenumbering,
};
use crate::subject::table_fill::interface::TableFillServicePort;
use crate::subject::table_write::interface::TableWriteServicePort as _;
use crate::subject::worker_tables::interface::WorkerTablesServicePort as _;
use instrumentation::Off;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::fill_writer::interface::FillWriterServicePort as _;
use ryo_table::row_lookup::types::IndexSpare;
use ryo_table::table::interface::TableServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::RowNumber;
use ryo_table::table_columns::interface::TableColumnsServicePort;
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
    let mut row = vec![CellWord::default(); schema.as_ref().len()];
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
    let mut writer = store.write_filled(schema);
    for col in cols {
        let mut data = TableFillServicePort::take(&mut writer);
        data.0.extend_from_slice(col);
        TableFillServicePort::column(&mut writer, data);
    }
    writer.filled()
}
/// Read and compare the whole table through the port.
pub(crate) fn assert_rows(read: &impl StoredReadServicePort, expected: &[&[u64]]) {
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
    let service = ryo_table::factory::new(
        Off,
        ryo_table::row_key::factory::new(Off),
        ryo_table::row_lookup::factory::new(Off, IndexSpare::default()),
    );
    let mut reserved = service.reserved_words(999.into());
    service.reserve(&mut reserved, 0xffff_0017.into(), 88.into());
    let mut map = service.word_map(WordRenumbering(&[11, 22, 33].map(Half::from)), reserved);
    service.own(&mut map, 3.into(), 77.into());
    map
}
/// Create one real packed piece from a sample.
pub(crate) fn piece(
    store: &mut CountingStore,
    schema: &Shape,
    home: u64,
    sample: &[&[u64]],
) -> <CountingStore as PackTablesServicePort>::Packed {
    let table = rows(store, schema, sample);
    let columns = schema.as_ref().iter().map(|_| PackedColumn::Original);
    store
        .pack(&table, home.into(), columns)
        .expect("fixture block")
}

/// Stream each selected column through its cursor, without copying the source.
pub(crate) fn projection<'a>(
    source: &'a impl TableColumnsServicePort,
    columns: impl ExactSizeIterator<Item = ColumnNumber> + 'a,
    rows: impl Iterator<Item = RowNumber> + Clone + 'a,
) -> impl ExactSizeIterator<Item = impl Iterator<Item = CellWord> + 'a> + 'a {
    columns.map(move |column| {
        let cursor = source.column(column);
        rows.clone().map(move |row| cursor.at(row))
    })
}
