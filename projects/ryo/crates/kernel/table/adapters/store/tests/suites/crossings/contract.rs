//! Crossing sequence and in-place filled-read contract tests (`tests.tsv:29`).

use crate::subject::ColumnPoolService;
use crate::subject::tables::types::StorePoint;
use crate::support::instruments::recorder::{Event, LocalInstruments};
use crate::support::shape::builder::make_shape;
use instrumentation::PointName;
use ryo_table::{
    CellKind, CellWord, ColumnNumber, ColumnRead as _, Count, RowCount, RowNumber,
    StoreFactory as _, StoredRead as _, TableColumns as _, TableFill as _, TableWrite as _,
    Tables as _, WorkerShare,
};

#[test]
fn store_reads_filled_cells_in_place() {
    let kit = LocalInstruments::default();
    let stores = crate::worker_builder::stores(ColumnPoolService::new(kit.clone()), kit.clone());
    let mut store = stores.worker(WorkerShare(Count::from(1)));
    let shape = make_shape(&[("a", CellKind::Number), ("b", CellKind::Number)]);
    let prepared = store.prepare(&shape);

    // Check exact expected set-call event sequence on fill + validate + bind.
    kit.clear();
    let mut filler = store.write_filled(&prepared);
    let mut col_a = filler.take();
    col_a.push(CellWord::from(10_u64));
    filler.column(col_a);
    let mut col_b = filler.take();
    col_b.push(CellWord::from(20_u64));
    filler.column(col_b);
    let validated = match store.filled(filler) {
        Ok(slot) => slot,
        Err(error) => panic!("filled failed: {error:?}"),
    };
    let table = store.bound(&validated);

    let events = kit.events();
    let p_write_filled: PointName = StorePoint::TablesWriteFilled.into();
    let p_pool_list: PointName = StorePoint::PoolList.into();
    let p_pool_take: PointName = StorePoint::PoolTake.into();
    let p_take: PointName = StorePoint::FillTake.into();
    let p_col: PointName = StorePoint::FillColumn.into();
    let p_filled: PointName = StorePoint::TablesFilled.into();
    assert_eq!(
        events,
        vec![
            Event::Enter(p_write_filled),
            Event::Enter(p_pool_list),
            Event::Leave(p_pool_list),
            Event::Enter(p_pool_take),
            Event::Leave(p_pool_take),
            Event::Leave(p_write_filled),
            Event::Enter(p_take),
            Event::Leave(p_take),
            Event::Enter(p_col),
            Event::Leave(p_col),
            Event::Enter(p_take),
            Event::Leave(p_take),
            Event::Enter(p_col),
            Event::Leave(p_col),
            Event::Enter(p_filled),
            Event::Outcome(p_filled, instrumentation::outcome_literal(b"ok")),
            Event::Leave(p_filled),
        ]
    );

    // Reading Number-only fills at N and 4N through cell() and column().at() triggers ZERO translations.
    kit.clear();
    for count in [16_u32, 64_u32] {
        let mut fill = store.write_filled(&prepared);
        let col0: Vec<CellWord> = (0..count)
            .map(|row| CellWord::from(u64::from(row)))
            .collect();
        let col1: Vec<CellWord> = (0..count)
            .map(|row| CellWord::from(u64::from(row) * 3))
            .collect();
        fill.column(col0);
        fill.column(col1);
        let slot = match store.filled(fill) {
            Ok(valid) => valid,
            Err(error) => panic!("filled failed: {error:?}"),
        };
        let bound = store.bound(&slot);
        let reader = store.read(&bound);
        let cursor = reader.column(ColumnNumber::from(1));
        for row in 0..count {
            let ord = RowNumber::from(row);
            assert_eq!(
                reader.cell(ord, ColumnNumber::from(0)),
                CellWord::from(u64::from(row))
            );
            assert_eq!(cursor.at(ord), CellWord::from(u64::from(row) * 3));
        }
    }
    assert_eq!(kit.pair(StorePoint::ReaderTranslate), (0, 0));

    // Planted owned write enters pool.list / pool.take / writer.finish and reads identically.
    let mut writer = store.write(&prepared, RowCount::from(2));
    writer.row(&[CellWord::from(1_u64), CellWord::from(2_u64)]);
    let owned = writer.finish();
    assert_eq!(
        store
            .read(&owned)
            .cell(RowNumber::from(0), ColumnNumber::from(1)),
        CellWord::from(2_u64)
    );
    assert_eq!(kit.pair(StorePoint::PoolTake), (3, 3));
    store.release(table);
    store.release(owned);
}
