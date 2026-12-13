//! Store instrumentation point coverage and typed outcome contract tests (`tests.tsv:36`).

use crate::subject::ColumnPoolService;
use crate::subject::tables::types::StorePoint;
use crate::support::instruments::recorder::LocalInstruments;
use crate::support::shape::builder::make_shape;
use instrumentation::outcome_literal;
use ryo_table::{
    AnswerLocation, AnswerWrite as _, CellKind, CellWord, ColumnNumber, Count, FileRenumbering,
    Half, PackTables as _, PackedColumn, RowCount, RowHit, RowNumber, StoreFactory as _,
    TableColumns as _, TableError, TableFill, TableRead as _, TableWrite, Tables as _,
    WordRenumbering, WorkerShare,
};

/// All 29 `StorePoint` variants that must record balanced positive enters and leaves.
const ALL_STORE_POINTS: [StorePoint; 29] = [
    StorePoint::TableOwned,
    StorePoint::PackSlice,
    StorePoint::ReaderMatching,
    StorePoint::FactoryWorker,
    StorePoint::TablesPrepare,
    StorePoint::TablesWrite,
    StorePoint::TablesWriteRetained,
    StorePoint::TablesWriteFilled,
    StorePoint::TablesDistinct,
    StorePoint::TablesRelease,
    StorePoint::TablesPack,
    StorePoint::TablesRenumber,
    StorePoint::TablesPopulation,
    StorePoint::TablesAnswers,
    StorePoint::ReaderTranslate,
    StorePoint::ReaderIndex,
    StorePoint::PopulationPostings,
    StorePoint::PopulationFull,
    StorePoint::WriterColumn,
    StorePoint::WriterGather,
    StorePoint::WriterAppend,
    StorePoint::WriterFinish,
    StorePoint::FillTake,
    StorePoint::FillColumn,
    StorePoint::PoolTake,
    StorePoint::PoolShare,
    StorePoint::PoolList,
    StorePoint::PoolGive,
    StorePoint::TablesFilled,
];

/// Exercises pack, renumber, population, postings, full materialization, and answers on `store`.
fn exercise_pack_population_and_answers(
    store: &mut BuiltStore<ColumnPoolService<LocalInstruments>, LocalInstruments>,
    prepared: &crate::subject::PreparedShape,
    prepared_wrong: &crate::subject::PreparedShape,
) {
    let mut unsorted_w = store.write(prepared, RowCount::from(3));
    unsorted_w.row(&[
        CellWord::from((1_u64 << 32_u32) + 9),
        CellWord::from(30_u64),
    ]);
    unsorted_w.row(&[
        CellWord::from((1_u64 << 32_u32) + 2),
        CellWord::from(10_u64),
    ]);
    unsorted_w.row(&[
        CellWord::from((1_u64 << 32_u32) + 5),
        CellWord::from(20_u64),
    ]);
    let unsorted_t = unsorted_w.finish();

    let packed_ok = match store.pack(
        &unsorted_t,
        CellWord::from(1_u64),
        [PackedColumn::Original, PackedColumn::Original],
    ) {
        Ok(block) => block,
        Err(error) => panic!("pack ok failed: {error:?}"),
    };
    let packed_bad = store.pack(&unsorted_t, CellWord::from(1_u64), [PackedColumn::Original]);
    assert_eq!(
        packed_bad.err(),
        Some(TableError::WrongColumnCount {
            filled: Count::from(1),
            shape: Count::from(2),
        })
    );

    let files = [Half::from(0), Half::from(2)];
    let renumbered = store.renumber(packed_ok, FileRenumbering(&files), WordRenumbering(&[]));
    let pop_ok = match store.population(prepared, &[&renumbered]) {
        Ok(pop) => pop,
        Err(error) => panic!("population ok failed: {error:?}"),
    };
    assert_eq!(
        store.population(prepared_wrong, &[&renumbered]).err(),
        Some(TableError::ShapesDiffer)
    );
    let piece = store
        .pieces(&pop_ok, ColumnNumber::from(1), CellWord::from(10_u64))
        .next()
        .expect("piece");
    let _hit = piece.find(ColumnNumber::from(1), CellWord::from(10_u64), |_| {
        RowHit::Hit
    });
    let mut found = vec![RowNumber::from(99)];
    piece.matching(ColumnNumber::from(1), CellWord::from(10_u64), &mut found);
    assert_eq!(found, [RowNumber::from(1)]);
    let _full_col = store.read(&pop_ok).column(ColumnNumber::from(0));
    let _full_rows = store
        .read(&pop_ok)
        .rows_of(ColumnNumber::from(1), CellWord::from(10_u64));

    let mut ans = store.write_answers(prepared, RowCount::from(1));
    ans.answer(
        Box::from([CellWord::from(1_u64), CellWord::from(2_u64)]),
        AnswerLocation {
            line: Half::from(1),
            column: Half::from(1),
        },
    );
    let _answers = ans.finish();
    store.release(unsorted_t);
    store.release(pop_ok);
}

#[test]
fn store_enters_every_point() {
    let kit = LocalInstruments::default();
    let stores = crate::worker_builder::stores(ColumnPoolService::new(kit.clone()), kit.clone());
    let mut store = stores.worker(WorkerShare(Count::from(1)));

    let shape = make_shape(&[("node", CellKind::Node), ("num", CellKind::Number)]);
    let wrong_shape = make_shape(&[("other", CellKind::Number)]);
    let prepared = store.prepare(&shape);
    let prepared_wrong = store.prepare(&wrong_shape);

    kit.clear();
    let mut writer = store.write(&prepared, RowCount::from(2));
    assert_eq!(kit.pair(StorePoint::PoolTake), (1, 1));
    writer.row(&[CellWord::from(10_u64), CellWord::from(1_u64)]);
    writer.row(&[CellWord::from(10_u64), CellWord::from(1_u64)]);
    let table_a = writer.finish();

    let mut writer_b = store.write(&prepared, RowCount::from(2));
    let mut taken_col = TableFill::take(&mut writer_b);
    taken_col.push(CellWord::from(20_u64));
    TableFill::column(&mut writer_b, taken_col);
    TableWrite::column(&mut writer_b, vec![CellWord::from(2_u64)]);
    let table_b = writer_b.finish();

    let mut writer_c = store.write_retained(&prepared, RowCount::from(4));
    let reader_a = store.read(&table_a);
    writer_c.gather(
        &reader_a,
        &[RowNumber::from(0)],
        &[ColumnNumber::from(0), ColumnNumber::from(1)],
    );
    writer_c.append(&store.read(&table_b));
    let table_c = writer_c.finish();
    let _rows = store
        .read(&table_c)
        .rows_of(ColumnNumber::from(0), CellWord::from(10_u64));

    let deduped = store.distinct(table_a);
    store.release(deduped);

    let mut fill_ok = store.write_filled(&prepared);
    let mut f0 = fill_ok.take();
    f0.extend([
        CellWord::from((1_u64 << 32_u32) + 5),
        CellWord::from((1_u64 << 32_u32) + 6),
    ]);
    fill_ok.column(f0);
    let mut f1 = fill_ok.take();
    f1.extend([CellWord::from(100_u64), CellWord::from(200_u64)]);
    fill_ok.column(f1);
    let slot = match store.filled(fill_ok) {
        Ok(valid) => valid,
        Err(error) => panic!("filled ok failed: {error:?}"),
    };
    let bound = store.bound(&slot);
    let _translated_col = store.read(&bound).column(ColumnNumber::from(0));

    let mut fill_bad = store.write_filled(&prepared);
    fill_bad.column(vec![CellWord::from(1_u64)]);
    assert_eq!(
        store.filled(fill_bad).err(),
        Some(TableError::WrongColumnCount {
            filled: Count::from(1),
            shape: Count::from(2),
        })
    );

    exercise_pack_population_and_answers(&mut store, &prepared, &prepared_wrong);

    let _second = stores.worker(WorkerShare(Count::from(1)));
    store.release(table_b);
    store.release(table_c);
    store.release(bound);
    drop(store.prepare(&shape));

    for point in ALL_STORE_POINTS {
        let (enters, leaves) = kit.pair(point);
        assert!(enters > 0, "point {point:?} was never entered");
        assert_eq!(enters, leaves, "point {point:?} had unbalanced leaves");
    }

    let ok = outcome_literal(b"ok");
    let refused = outcome_literal(b"refused");
    for fallible in [
        StorePoint::TablesFilled,
        StorePoint::TablesPack,
        StorePoint::TablesPopulation,
    ] {
        assert_eq!(kit.outcomes(fallible), vec![ok, refused]);
    }
}

/// Factory for the selected test pool and recorder.
type TestFactory<P, I> = ryo_store::Stores<P, I, crate::worker_builder::TableWorker<I>>;
/// Concrete worker opened by the fixture.
type BuiltStore<P, I> = <TestFactory<P, I> as ryo_table::StoreFactory>::Store;
