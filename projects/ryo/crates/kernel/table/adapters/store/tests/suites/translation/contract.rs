//! Threshold-triggered lent-column translation contract tests (`tests.tsv:30`).

use crate::subject::ColumnPoolService;
use crate::subject::tables::types::StorePoint;
use crate::support::instruments::recorder::LocalInstruments;
use crate::support::shape::builder::make_shape;
use ryo_table::{
    CellKind, CellWord, ColumnNumber, ColumnRead as _, Count, Half, RowNumber, StoreFactory as _,
    StoredRead as _, TableColumns as _, TableFill as _, Tables as _, WordRenumbering, WorkerShare,
};
use ryo_table::{reserved_words, word_map};

/// Asserts that numeric columns stay lent across > `rows` cell and cursor asks without translating.
fn assert_numeric_stays_lent(
    store: &BuiltStore<ColumnPoolService<LocalInstruments>, LocalInstruments>,
    view: &<BuiltStore<ColumnPoolService<LocalInstruments>, LocalInstruments> as ryo_table::PackTables>::Table,
    kit: &LocalInstruments,
    rows: u32,
) {
    let reader = store.read(view);
    let cursor = reader.column(ColumnNumber::from(2));
    for row in 0_u32..rows {
        let ord = RowNumber::from(row);
        let expected = CellWord::from(u64::from(row) + 1000);
        assert_eq!(reader.cell(ord, ColumnNumber::from(2)), expected);
        assert_eq!(cursor.at(ord), expected);
    }
    assert_eq!(kit.pair(StorePoint::ReaderTranslate), (2, 2));
}

#[test]
fn a_lent_column_is_translated_once_inside_the_store() {
    let kit = LocalInstruments::default();
    let stores = crate::worker_builder::stores(ColumnPoolService::new(kit.clone()), kit.clone());
    let mut store = stores.worker(WorkerShare(Count::from(1)));
    let shape = make_shape(&[
        ("node", CellKind::Node),
        ("sym", CellKind::Symbol),
        ("num", CellKind::Number),
    ]);
    let prepared = store.prepare(&shape);

    // 128-row fill:
    // - cell threshold: asked * 8 >= 128 => 16th cell ask installs cache.
    // - column threshold: asked * 4 >= 128 => 32nd column ask installs cache.
    // - numeric column never translates.
    let rows = 128_u32;
    let mut filler = store.write_filled(&prepared);
    filler.column(
        (0..rows)
            .map(|row| CellWord::from((5_u64 << 32_u32) + u64::from(row)))
            .collect(),
    );
    filler.column(
        (0..rows)
            .map(|row| CellWord::from(u64::from(row)))
            .collect(),
    );
    filler.column(
        (0..rows)
            .map(|row| CellWord::from(u64::from(row) + 1000))
            .collect(),
    );
    let slot = match store.filled(filler) {
        Ok(valid) => valid,
        Err(error) => panic!("filled failed: {error:?}"),
    };
    let dict: Vec<Half> = (0..rows).map(|row| Half::from(row + 500)).collect();
    store.bind_words(&slot, || {
        word_map(
            WordRenumbering(&dict),
            reserved_words(CellWord::from(0_u64)),
        )
    });

    // Two distinct views of the same validated slot share one ask counter and translation cache.
    let view_a = store.bound(&slot);
    let view_b = store.bound(&slot);

    // 1. Cell threshold on column 0 (Node): 15 sparse cell asks stay untranslated; 16th installs once.
    for ask in 0_u32..15 {
        let reader = if ask % 2 == 0 {
            store.read(&view_a)
        } else {
            store.read(&view_b)
        };
        assert_eq!(
            reader.cell(RowNumber::from(ask), ColumnNumber::from(0)),
            CellWord::from(u64::from(ask))
        );
    }
    assert_eq!(kit.pair(StorePoint::ReaderTranslate), (0, 0));
    assert_eq!(
        store
            .read(&view_b)
            .cell(RowNumber::from(15), ColumnNumber::from(0)),
        CellWord::from(15_u64)
    );
    assert_eq!(kit.pair(StorePoint::ReaderTranslate), (1, 1));

    // Warm reads on both views do not translate again.
    for row in 0_u32..rows {
        assert_eq!(
            store
                .read(&view_a)
                .cell(RowNumber::from(row), ColumnNumber::from(0)),
            CellWord::from(u64::from(row))
        );
    }
    assert_eq!(kit.pair(StorePoint::ReaderTranslate), (1, 1));

    // 2. Column threshold on column 1 (Symbol): 31 column asks stay untranslated; 32nd installs once.
    for ask in 0_u32..31 {
        let reader = if ask % 2 == 0 {
            store.read(&view_a)
        } else {
            store.read(&view_b)
        };
        let cursor = reader.column(ColumnNumber::from(1));
        assert_eq!(
            cursor.at(RowNumber::from(ask)),
            CellWord::from(u64::from(ask) + 500)
        );
    }
    assert_eq!(kit.pair(StorePoint::ReaderTranslate), (1, 1));
    let reader_install = store.read(&view_a);
    let installed_cursor = reader_install.column(ColumnNumber::from(1));
    assert_eq!(
        installed_cursor.at(RowNumber::from(127)),
        CellWord::from(627_u64)
    );
    assert_eq!(kit.pair(StorePoint::ReaderTranslate), (2, 2));

    // Repeated warm column asks do not translate again.
    let reader_warm = store.read(&view_b);
    let warm_cursor = reader_warm.column(ColumnNumber::from(1));
    assert_eq!(warm_cursor.at(RowNumber::from(42)), CellWord::from(542_u64));
    assert_eq!(kit.pair(StorePoint::ReaderTranslate), (2, 2));

    assert_numeric_stays_lent(&store, &view_a, &kit, rows);
}

/// Factory for the selected test pool and recorder.
type TestFactory<P, I> = ryo_store::Stores<P, I, crate::worker_builder::TableWorker<I>>;
/// Concrete worker opened by the fixture.
type BuiltStore<P, I> = <TestFactory<P, I> as ryo_table::StoreFactory>::Store;
