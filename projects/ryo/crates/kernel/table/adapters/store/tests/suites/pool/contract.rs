//! External `ColumnPool` batching, `write_prefix`, drop returns, and `StorePoint` conversion tests (`tests.tsv:37`).

use crate::subject::ColumnPoolService;
use crate::subject::column_pool::interface::ColumnBatch as _;
use crate::subject::column_pool::interface::ColumnPool as _;
use crate::subject::column_pool::types::PoolColumns;
use crate::subject::tables::types::StorePoint;
use crate::support::pool::fake::CountingPool;
use crate::support::shape::builder::make_shape;
use instrumentation::{Off, PointName, point_literal};
use ryo_table::{
    CellKind, CellWord, ColumnNumber, Count, RowCount, RowNumber, StoreFactory as _,
    StoredRead as _, TableFill, TableWrite, Tables as _, WorkerShare,
};

#[test]
fn stores_take_and_give_columns_through_the_injected_pool() {
    // Public PointName conversion check.
    let take_point: PointName = StorePoint::PoolTake.into();
    assert_eq!(take_point, point_literal(b"store.pool.take"));

    let pool = CountingPool::default();
    let stores = crate::worker_builder::stores(pool.clone(), Off);
    let shape_one = make_shape(&[("a", CellKind::Number)]);
    let shape_three = make_shape(&[
        ("a", CellKind::Number),
        ("b", CellKind::Number),
        ("c", CellKind::Number),
    ]);

    {
        let mut store = stores.worker(WorkerShare(Count::from(1)));
        assert_eq!(pool.calls().shares, 1);

        // 1. write opens all 3 columns in ONE list + ONE take; unfinished drop returns via ONE give.
        let prep_three = store.prepare(&shape_three);
        {
            let _unfinished = store.write(&prep_three, RowCount::from(8));
            assert_eq!(pool.calls().lists, 1);
            assert_eq!(pool.calls().takes, 1);
            assert_eq!(pool.calls().taken_columns, 3);
        }
        assert_eq!(pool.calls().gives, 1);

        // 2. Build a 1-column source (even empty) and call write_prefix for a 3-column shape:
        //    acquires ONLY source.width() == 1 column in ONE take; externally built tails add NO take!
        let prep_one = store.prepare(&shape_one);
        let mut src_writer = store.write(&prep_one, RowCount::from(2));
        src_writer.row(&[CellWord::from(11_u64)]);
        src_writer.row(&[CellWord::from(22_u64)]);
        let source = src_writer.finish();
        let takes_before_prefix = pool.calls().takes;
        let columns_before_prefix = pool.calls().taken_columns;

        let src_reader = store.read(&source);
        let mut prefix_writer = store.write_prefix(&prep_three, &src_reader);
        assert_eq!(pool.calls().takes, takes_before_prefix + 1);
        assert_eq!(pool.calls().taken_columns, columns_before_prefix + 1);
        prefix_writer.append(&src_reader);
        // Adopt two computed tail buffers without taking from pool.
        TableWrite::column(
            &mut prefix_writer,
            vec![CellWord::from(100_u64), CellWord::from(200_u64)],
        );
        TableWrite::column(
            &mut prefix_writer,
            vec![CellWord::from(300_u64), CellWord::from(400_u64)],
        );
        assert_eq!(pool.calls().takes, takes_before_prefix + 1);
        let extended = prefix_writer.finish();
        assert_eq!(store.read(&extended).width(), Count::from(3));
        assert_eq!(
            store
                .read(&extended)
                .cell(RowNumber::from(1), ColumnNumber::from(2)),
            CellWord::from(400_u64)
        );

        // 3. Explicit TableFill::take on a write_prefix tail column acquires its own column from the pool,
        //    while write -> TableFill::take -> TableFill::column reuses the pre-acquired slot without extra take.
        let mut tail_writer = store.write_prefix(&prep_three, &src_reader);
        tail_writer.append(&src_reader);
        let takes_before_tail = pool.calls().takes;
        let mut tail_col = TableFill::take(&mut tail_writer);
        assert_eq!(pool.calls().takes, takes_before_tail + 1);
        tail_col.extend_from_slice(&[CellWord::from(5_u64), CellWord::from(6_u64)]);
        TableFill::column(&mut tail_writer, tail_col);
        TableWrite::column(
            &mut tail_writer,
            vec![CellWord::from(7_u64), CellWord::from(8_u64)],
        );
        let tail_table = tail_writer.finish();

        let mut reuse_writer = store.write(&prep_one, RowCount::from(4));
        let takes_before_reuse = pool.calls().takes;
        let mut reused_col = TableFill::take(&mut reuse_writer);
        assert_eq!(pool.calls().takes, takes_before_reuse);
        reused_col.push(CellWord::from(5_u64));
        TableFill::column(&mut reuse_writer, reused_col);
        let explicit_table = reuse_writer.finish();
        store.release(tail_table);

        // 4. Empty 1-column source still opens source.width() == 1 column on write_prefix.
        let empty_src = store.write(&prep_one, RowCount::from(0)).finish();
        let empty_reader = store.read(&empty_src);
        let taken_before_empty_prefix = pool.calls().taken_columns;
        let mut empty_prefix = store.write_prefix(&prep_three, &empty_reader);
        assert_eq!(pool.calls().taken_columns, taken_before_empty_prefix + 1);
        empty_prefix.append(&empty_reader);
        store.release(empty_prefix.finish());

        // Dropping clones returns columns only on last drop.
        let gives_before_clone = pool.calls().gives;
        let ext_clone = extended.clone();
        store.release(ext_clone);
        assert_eq!(pool.calls().gives, gives_before_clone);
        store.release(extended);
        assert_eq!(pool.calls().gives, gives_before_clone + 1);

        store.release(source);
        store.release(explicit_table);
        store.release(empty_src);
    }
    assert_eq!(pool.calls().restores, 1);

    // 5. Real ColumnPoolService nested shares + PoolColumns public API check.
    let service = ColumnPoolService::new(Off);
    let outer = service.share(WorkerShare(Count::from(1)));
    let mut cols = service.list(Count::from(2));
    service.take(RowCount::from(16), Count::from(2), &mut cols);
    let inner = service.share(WorkerShare(Count::from(4)));
    service.give(cols);
    drop(inner);
    drop(outer);

    let mut donor = PoolColumns::with_capacity(Count::from(1));
    let mut dest = PoolColumns::with_capacity(Count::from(1));
    dest.take_from(&mut donor, RowCount::from(4), Count::from(1));
}
