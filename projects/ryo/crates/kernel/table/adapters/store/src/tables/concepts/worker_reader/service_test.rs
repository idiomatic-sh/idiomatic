//! Unit tests for `WorkerReader`, `WorkerColumn` `Copy`, namespace parity, reserved words, bind order, and borrow proof.

use super::types::{WorkerPieces, WorkerReader};
use crate::column_pool::service::ColumnPoolService;
use crate::tables::concepts::worker_column::types::{ColumnCursor, WorkerColumn};
use crate::tables::concepts::worker_reader::interface::TableView as _;
use crate::tables::concepts::worker_table::types::TableStorage;
use crate::tables::types_test::{test_node, test_shape};
use instrumentation::Off;
use ryo_table::table::service::{reserved_words, word_map};
use ryo_table::{
    CellKind, CellWord, ColumnNumber, ColumnRead as _, Count, Half, RowCount, RowNumber,
    StoreFactory as _, StoredRead as _, TableColumns as _, TableError, TableFill as _,
    TableWrite as _, Tables as _, WordRenumbering, WorkerShare,
};
use std::cell::Cell;

#[test]
fn a_reader_and_a_column_are_copy() {
    const fn require_copy<T>()
    where
        T: Copy,
    {
    }

    require_copy::<WorkerReader<'_, WorkerContext<ColumnPoolService<Off>, Off>>>();
    require_copy::<WorkerColumn<'_>>();

    let stores =
        crate::tables::types_test::worker_builder::stores(ColumnPoolService::new(Off), Off);
    let mut store = stores.worker(WorkerShare(Count::from(1)));
    let shape = test_shape(&[("n", CellKind::Number)]);
    let prepared = store.prepare(&shape);
    let table = store.write(&prepared, RowCount::from(0)).finish();
    let reader = WorkerReader::of_table(&table);
    let copied = reader;
    assert_eq!(reader.rows(), copied.rows());
    let mut pieces = WorkerPieces::for_table(&table, ColumnNumber::from(0), CellWord::from(0_u64));
    assert!(pieces.next().is_some());
}

#[test]
fn file_columns_match_owned_cells_in_the_executor_namespace() {
    let stores =
        crate::tables::types_test::worker_builder::stores(ColumnPoolService::new(Off), Off);
    let mut store = stores.worker(WorkerShare(Count::from(1)));
    let shape = test_shape(&[
        ("node", CellKind::Node),
        ("sym", CellKind::Symbol),
        ("num", CellKind::Number),
    ]);
    let prepared = store.prepare(&shape);

    // Filled table with file-half encoded nodes and file-local symbols.
    let mut filler = store.write_filled(&prepared);
    filler.column(vec![test_node(9, 4), test_node(9, 11)]);
    filler.column(vec![CellWord::from(0_u64), CellWord::from(1_u64)]);
    filler.column(vec![CellWord::from(100_u64), CellWord::from(200_u64)]);
    let slot = match store.filled(filler) {
        Ok(validated) => validated,
        Err(error) => panic!("filled failed: {error:?}"),
    };
    let map_words = [Half::from(50), Half::from(60)];
    store.bind_words(&slot, || {
        word_map(
            WordRenumbering(&map_words),
            reserved_words(CellWord::from(12_u64)),
        )
    });
    let filled_table = store.bound(&slot);

    // Equivalent computed owned table in executor run namespace.
    let mut writer = store.write(&prepared, RowCount::from(2));
    writer.row(&[
        CellWord::from(4_u64),
        CellWord::from(50_u64),
        CellWord::from(100_u64),
    ]);
    writer.row(&[
        CellWord::from(11_u64),
        CellWord::from(60_u64),
        CellWord::from(200_u64),
    ]);
    let owned_table = writer.finish();

    let filled_reader = store.read(&filled_table);
    let owned_reader = store.read(&owned_table);
    for col in 0_u32..3 {
        let col_num = ColumnNumber::from(col);
        let filled_col = filled_reader.column(col_num);
        let owned_col = owned_reader.column(col_num);
        for row in 0_u32..2 {
            let row_num = RowNumber::from(row);
            assert_eq!(
                filled_reader.cell(row_num, col_num),
                owned_reader.cell(row_num, col_num)
            );
            assert_eq!(filled_col.at(row_num), owned_col.at(row_num));
        }
    }
}

#[test]
fn reserved_cells_are_not_file_dictionary_offsets() {
    let stores =
        crate::tables::types_test::worker_builder::stores(ColumnPoolService::new(Off), Off);
    let mut store = stores.worker(WorkerShare(Count::from(1)));
    let shape = test_shape(&[("sym", CellKind::Symbol)]);
    let prepared = store.prepare(&shape);

    // Build 139 fact_view.rs:181-190:
    // unknown_symbol(23) -> 214 (32-bit reserved slot), NO_SYMBOL (u32::MAX) -> absent word 12.
    let no_symbol = CellWord::from(u64::from(u32::MAX));
    let unknown_23 = CellWord::from(u64::from(u32::MAX - 1 - 23));
    let file_local_0 = CellWord::from(0_u64);

    let mut filler = store.write_filled(&prepared);
    filler.column(vec![file_local_0, unknown_23, no_symbol]);
    let slot = match store.filled(filler) {
        Ok(validated) => validated,
        Err(error) => panic!("filled failed: {error:?}"),
    };
    let mut reserved = reserved_words(CellWord::from(12_u64));
    ryo_table::table::service::reserve(&mut reserved, unknown_23, CellWord::from(214_u64));
    let dict = [Half::from(500)];
    store.bind_words(&slot, || word_map(WordRenumbering(&dict), reserved));

    let table = store.bound(&slot);
    let reader = store.read(&table);
    let col = reader.column(ColumnNumber::from(0));
    assert_eq!(
        reader.cell(RowNumber::from(0), ColumnNumber::from(0)),
        CellWord::from(500_u64)
    );
    assert_eq!(
        reader.cell(RowNumber::from(1), ColumnNumber::from(0)),
        CellWord::from(214_u64)
    );
    assert_eq!(
        reader.cell(RowNumber::from(2), ColumnNumber::from(0)),
        CellWord::from(12_u64)
    );
    assert_eq!(col.at(RowNumber::from(1)), CellWord::from(214_u64));
    assert_eq!(col.at(RowNumber::from(2)), CellWord::from(12_u64));
}

#[test]
fn validated_slot_preserves_bind_order() {
    let stores =
        crate::tables::types_test::worker_builder::stores(ColumnPoolService::new(Off), Off);
    let mut store = stores.worker(WorkerShare(Count::from(1)));
    let shape = test_shape(&[("sym", CellKind::Symbol), ("node", CellKind::Node)]);
    let prepared = store.prepare(&shape);

    let node_a = test_node(4, 3);
    let node_b = test_node(5, 3);

    let mut fill_a = store.write_filled(&prepared);
    fill_a.column(vec![CellWord::from(0_u64)]);
    fill_a.column(vec![node_a]);
    let slot_a = match store.filled(fill_a) {
        Ok(slot) => slot,
        Err(error) => panic!("slot_a failed: {error:?}"),
    };

    let mut fill_b = store.write_filled(&prepared);
    fill_b.column(vec![CellWord::from(0_u64)]);
    fill_b.column(vec![node_b]);
    let slot_b = match store.filled(fill_b) {
        Ok(slot) => slot,
        Err(error) => panic!("slot_b failed: {error:?}"),
    };

    // Unbound slot reads without installing a word map (symbols pass raw, nodes strip file half).
    let unbound_a = store.bound(&slot_a);
    assert_eq!(
        store
            .read(&unbound_a)
            .cell(RowNumber::from(0), ColumnNumber::from(0)),
        CellWord::from(0_u64)
    );
    assert_eq!(
        store
            .read(&unbound_a)
            .cell(RowNumber::from(0), ColumnNumber::from(1)),
        CellWord::from(3_u64)
    );

    // Bind in reverse fill order (B then A); raw preserves original words before and after binding.
    for (slot, expected_raw, mapped_sym) in [
        (&slot_b, node_b, Half::from(29)),
        (&slot_a, node_a, Half::from(17)),
    ] {
        assert_eq!(
            store
                .raw(slot)
                .cell(RowNumber::from(0), ColumnNumber::from(1)),
            expected_raw
        );
        let calls = Cell::new(0_usize);
        for _ in 0_usize..2_usize {
            store.bind_words(slot, || {
                calls.set(calls.get() + 1);
                word_map(
                    WordRenumbering(&[mapped_sym]),
                    reserved_words(CellWord::from(9_u64)),
                )
            });
        }
        assert_eq!(calls.get(), 1);
        assert_eq!(
            store
                .raw(slot)
                .cell(RowNumber::from(0), ColumnNumber::from(1)),
            expected_raw
        );
        let bound = store.bound(slot);
        assert_eq!(
            store
                .read(&bound)
                .cell(RowNumber::from(0), ColumnNumber::from(0)),
            CellWord::from(u64::from(u32::from(mapped_sym)))
        );
        assert_eq!(
            store
                .read(&bound)
                .cell(RowNumber::from(0), ColumnNumber::from(1)),
            CellWord::from(3_u64)
        );
    }

    // Malformed fills refuse with UnequalColumnLengths and WrongColumnCount.
    let mut unequal = store.write_filled(&prepared);
    unequal.column(Vec::new());
    unequal.column(vec![CellWord::from(1_u64)]);
    assert_eq!(
        store.filled(unequal).err(),
        Some(TableError::UnequalColumnLengths)
    );

    let mut narrow = store.write_filled(&prepared);
    narrow.column(vec![CellWord::from(1_u64)]);
    assert_eq!(
        store.filled(narrow).err(),
        Some(TableError::WrongColumnCount {
            filled: Count::from(1),
            shape: Count::from(2),
        })
    );
}

#[test]
fn real_fact_access_borrows_the_submitted_buffer() {
    let stores =
        crate::tables::types_test::worker_builder::stores(ColumnPoolService::new(Off), Off);
    let mut store = stores.worker(WorkerShare(Count::from(1)));
    let shape = test_shape(&[("num", CellKind::Number)]);
    let prepared = store.prepare(&shape);

    for count in [16_usize, 64_usize] {
        let submitted: Vec<CellWord> = (0..count)
            .map(|row| CellWord::from(u64::try_from(row).expect("row fits u64")))
            .collect();
        let submitted_ptr = submitted.as_ptr();

        let mut filler = store.write_filled(&prepared);
        filler.column(submitted);
        let slot = match store.filled(filler) {
            Ok(validated) => validated,
            Err(error) => panic!("filled failed: {error:?}"),
        };
        let table = store.bound(&slot);
        let reader = store.read(&table);
        let col = reader.column(ColumnNumber::from(0));

        match col.0 {
            ColumnCursor::Numbers(slice) => {
                assert_eq!(slice.as_ptr(), submitted_ptr);
                assert_eq!(slice.len(), count);
            }
            other @ (ColumnCursor::Owned(_)
            | ColumnCursor::Nodes(_)
            | ColumnCursor::Words(..)
            | ColumnCursor::Packed(..)
            | ColumnCursor::Population { .. }
            | ColumnCursor::Empty) => {
                panic!("expected lent Numbers cursor borrowing submitted buffer, got {other:?}");
            }
        }

        for idx in 0..count {
            let row = RowNumber::from(u32::try_from(idx).expect("idx fits u32"));
            let expected = CellWord::from(u64::try_from(idx).expect("idx fits u64"));
            assert_eq!(reader.cell(row, ColumnNumber::from(0)), expected);
            assert_eq!(col.at(row), expected);
        }

        let inner = table.inner().expect("filled table attached");
        match &inner.storage {
            TableStorage::Filled(lent) => {
                assert_eq!(lent.columns[0].as_ptr(), submitted_ptr);
                assert!(lent.cache.cells[0].get().is_none());
            }
            other @ (TableStorage::Owned(_) | TableStorage::Population(_)) => {
                panic!("expected TableStorage::Filled, got {other:?}");
            }
        }
    }

    // Deliberately read a computed owned buffer and verify its cursor borrows the owned slice directly.
    let mut writer = store.write(&prepared, RowCount::from(3));
    writer.row(&[CellWord::from(1_u64)]);
    writer.row(&[CellWord::from(2_u64)]);
    writer.row(&[CellWord::from(3_u64)]);
    let owned = writer.finish();
    let reader = store.read(&owned);
    let col = reader.column(ColumnNumber::from(0));
    let owned_inner = owned.inner().expect("owned table attached");
    let owned_ptr = match &owned_inner.storage {
        TableStorage::Owned(data) => data.columns[0].as_ptr(),
        other @ (TableStorage::Filled(_) | TableStorage::Population(_)) => {
            panic!("expected TableStorage::Owned, got {other:?}");
        }
    };
    match col.0 {
        ColumnCursor::Owned(slice) => {
            assert_eq!(slice.as_ptr(), owned_ptr);
            assert_eq!(slice.len(), 3);
        }
        other @ (ColumnCursor::Numbers(_)
        | ColumnCursor::Nodes(_)
        | ColumnCursor::Words(..)
        | ColumnCursor::Packed(..)
        | ColumnCursor::Population { .. }
        | ColumnCursor::Empty) => {
            panic!("expected Owned cursor, got {other:?}");
        }
    }
    assert_eq!(
        reader.cell(RowNumber::from(1), ColumnNumber::from(0)),
        CellWord::from(2_u64)
    );
    assert_eq!(col.at(RowNumber::from(2)), CellWord::from(3_u64));
}

/// Pool, room, column, and population services bound to a test worker.
type WorkerContext<P, I> = crate::tables::concepts::worker_table::service::TableService<
    P,
    I,
    crate::tables::concepts::worker_room::service::RoomService<I>,
    crate::tables::concepts::kept_indexes::service::IndexService<I>,
    crate::tables::concepts::worker_column::service::ColumnService<I>,
    crate::tables::concepts::population::service::PopulationService<
        I,
        crate::tables::concepts::worker_room::service::RoomService<I>,
        crate::tables::concepts::kept_indexes::service::IndexService<I>,
    >,
>;
