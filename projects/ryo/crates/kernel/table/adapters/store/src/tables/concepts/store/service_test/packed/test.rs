//! Pack one independently supplied column, then inspect the encoded block.
use super::super::super::interface::StoreServicePort;
use crate::tables::concepts::packed_table::types::{HomeFile, PackedTable};
use crate::tables::concepts::worker_room;
use crate::tables::concepts::worker_table::interface::WorkerTableServicePort as _;
use crate::tables::concepts::worker_table::types::WorkerTable;
use crate::tables::types_test;
use crate::tables::types_test::SpanProbe;
use ryo_table::column_pool::interface::ColumnPoolServicePort as _;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::pack_tables::interface::PackTablesServicePort;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::errors::TableError;
use ryo_table::table::types::PackedColumn::Original;
use ryo_table::table::types::{CellKind, CellWord, Count, RowCount};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use ryo_table::tables::types::WorkerShare;
use std::ops::Deref;
use std::rc::Rc;

#[test]
fn checks_the_source_and_encoded_column_against_the_same_fixture() {
    let probe = SpanProbe::default();
    let pool = types_test::pool::new(probe.clone());
    let share = pool.share(WorkerShare(1.into()));
    let rooms = Rc::new(worker_room::factory::new(probe.clone()));
    let context = types_test::context_with_instruments(
        pool.for_share(&share),
        Rc::clone(&rooms),
        probe.clone(),
    );
    let operations = types_test::worker_operations(Rc::clone(&context), &probe);
    let storage = types_test::column_storage(rooms, share);
    let declaration = types_test::test_shape(&[("symbol", CellKind::Symbol)]);
    let table = context.wrap_owned(
        declaration,
        3.into(),
        ryo_table::column_pool::types::PoolColumns(vec![vec![
            3_u64.into(),
            2_u64.into(),
            3_u64.into(),
        ]]),
    );
    check(
        &mut super::super::super::factory::new(context, probe.clone(), operations, storage),
        &table,
    );
}
/// Exercise both a directly wrapped column and the output of the worker writer.
pub(in super::super) fn check<P, R, X, L, A, T>(
    service: &mut (impl StoreServicePort + PackTablesServicePort<Table = T, Packed = PackedTable>),
    table: &T,
) where
    T: Clone + Deref<Target = WorkerTable<P, R, X, L, A>>,
{
    let declaration = types_test::test_shape(&[("symbol", CellKind::Symbol)]);
    let width = Count::from(1);
    let rows = RowCount::from(3);
    let origin = CellWord::from(1_u64);
    let middle = CellWord::from(2_u64);
    assert_eq!(service.columns(table).rows(), rows);
    assert_eq!(
        service.columns(table).cell(0.into(), 0.into()),
        CellWord::from(3_u64)
    );
    assert_eq!(service.columns(table).column(0.into()).at(1.into()), middle);
    let storage = &table.inner_rc().expect("source").storage;
    let wrong = TableError::WrongColumnCount {
        filled: 0.into(),
        shape: width,
    };

    assert_eq!(
        service
            .pack_columns(storage, &declaration, width, rows, origin, [])
            .map(|block| block.rows),
        Err(wrong.clone())
    );
    assert_eq!(
        service
            .pack_columns(storage, &declaration, width, rows, origin, [Original])
            .map(|block| block.rows),
        Ok(rows)
    );
    assert_eq!(
        service.pack(table, origin, []).map(|block| block.rows),
        Err(wrong)
    );
    assert_eq!(
        service
            .pack(table, origin, [Original])
            .map(|block| block.rows),
        Ok(rows)
    );

    let packed = service.pack(table, origin, [Original]).expect("packed");
    assert_eq!(packed.home, HomeFile(1));
    assert_eq!(service.packed(&packed).cell(1.into(), 0.into()), middle);
    assert_eq!(
        service.packed(&packed).cell(2.into(), 0.into()),
        CellWord::from(3_u64)
    );
    assert_eq!(service.packed(&packed).rows(), rows);
}
