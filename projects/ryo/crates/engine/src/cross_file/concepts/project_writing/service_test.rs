//! Packed source symbols are resolved into the active worker dictionary.
use super::interface::{ProjectWritingServicePort, SliceServicePort as _};
use crate::scan::service_test::fake_store::Store;
use instrumentation::Off;
use ryo_operators::worker_frame::interface::WorkerFrameServicePort as _;
use ryo_operators::worker_write::interface::WorkerWriteServicePort as _;
use ryo_relations::cells::types::FileId;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::interface::LookupServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_symbols::lookup::types::TextBytes;
use ryo_symbols::lookup::types::TextId;
use ryo_table::fill_writer::interface::FillWriterServicePort;
use ryo_table::pack_tables::interface::PackTablesServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::ColumnName;
use ryo_table::table::types::Count;
use ryo_table::table::types::PackedColumn;
use ryo_table::table::types::RowCount;
use ryo_table::table::types::RowNumber;
use ryo_table::table::types::ShapeColumn;
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use std::sync::Arc;
#[test]
fn write_packed_slice_replaces_file_and_interns_symbols() {
    let catalog = Arc::new(crate::scan::service_test::catalog(Off));
    let symbols = Arc::new(crate::scan::service_test::symbols(Off));
    let words = crate::cross_file::service_test::dictionaries(Off);
    check(&super::factory::new(catalog, symbols, words, Off));
}
fn check<W>(service: &W)
where
    W: ProjectWritingServicePort,
{
    let factory = Store::default();
    let mut store = factory.worker(WorkerShare(Count::from(1_usize)));
    let shape = Shape::from(vec![
        ShapeColumn {
            name: ColumnName::from("file".to_owned()),
            kind: CellKind::File,
        },
        ShapeColumn {
            name: ColumnName::from("name".to_owned()),
            kind: CellKind::Symbol,
        },
    ]);
    let src_dict_service = crate::cross_file::service_test::dictionaries(Off);
    let mut src_dict = src_dict_service.layer(&FrozenDictionary::default());
    let sym = src_dict_service.intern(&mut src_dict, TextBytes::from(&b"pkg"[..]));
    let frozen = src_dict_service.freeze(src_dict);

    let prep = store.prepare(&shape);
    let mut writer = store.write(&prep, RowCount::from(1_usize));
    writer.row(&[
        CellWord::from(0_u64),
        CellWord::from(u64::from(u32::from(sym))),
    ]);
    let table = writer.finish();
    let packed = store
        .pack(
            &table,
            CellWord::from(0_u64),
            std::iter::repeat_with(|| PackedColumn::Original).take(2_usize),
        )
        .expect("pack");

    let mut buffers =
        crate::scan::service_test::worker(factory.worker(WorkerShare(Count::from(1_usize))));
    let buf_prep = buffers.writes().prepare(&shape);
    let mut filler = buffers.writes().write_filled(&buf_prep);
    let dst_dict_service = crate::cross_file::service_test::dictionaries(Off);
    let mut dst_dict = dst_dict_service.layer(&FrozenDictionary::default());
    let rows = W::Slice::from((service, (Some(&packed), &mut filler))).write_packed_slice(
        &[CellKind::File, CellKind::Symbol],
        &frozen,
        FileId::from(9_u32),
        &mut dst_dict,
    );
    assert_eq!(rows, Count::from(1_usize));
    let validated = FillWriterServicePort::filled(filler).expect("filled");
    let out_table = buffers.as_ref().bound(&validated);
    let reader = buffers.as_ref().read(&out_table);
    assert_eq!(
        reader.cell(RowNumber::from(0_u32), ColumnNumber::from(0_u32)),
        CellWord::from(9_u64)
    );
    let sym_cell = reader.cell(RowNumber::from(0_u32), ColumnNumber::from(1_u32));
    let mapped = TextId::from(u32::try_from(u64::from(sym_cell)).unwrap_or(u32::MAX));
    assert_eq!(
        <&[u8]>::from(dst_dict_service.text(&dst_dict, mapped)),
        b"pkg"
    );
}
