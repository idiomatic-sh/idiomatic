//! Unit tests for `WorkerReader`, `ColumnReader` `Copy`, namespace parity, reserved words, bind order, and borrow proof.

use crate::tables::concepts::worker_table::types::TableStorage;
use crate::tables::constants::NULL_WORD;
use crate::tables::types_test::{test_node, test_shape};
use instrumentation::Off;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::errors::TableError;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::Count;
use ryo_table::table::types::Half;
use ryo_table::table::types::RowCount;
use ryo_table::table::types::RowNumber;
use ryo_table::table::types::WordRenumbering;
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use ryo_table::table_fill::interface::TableFillServicePort as _;
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use std::cell::Cell;

#[test]
fn a_reader_and_a_column_are_copy() {
    const fn require_copy<T>(_: &T)
    where
        T: Copy,
    {
    }

    let stores = crate::tables::types_test::stores(crate::tables::types_test::pool::new(Off), Off);
    let mut store = stores.worker(WorkerShare(Count::from(1)));
    let shape = test_shape(&[("n", CellKind::Number)]);
    let prepared = store.prepare(&shape);
    let table = store.write(&prepared, RowCount::from(0)).finish();
    let reader = store.read(&table);
    require_copy(&reader.column(0.into()));
    let copied = reader;
    assert_eq!(reader.rows(), copied.rows());
    let mut pieces = store.pieces(&table, ColumnNumber::from(0), CellWord::from(0_u64));
    assert!(pieces.next().is_some());
}

#[test]
fn file_columns_match_owned_cells_in_the_executor_namespace() {
    let stores = crate::tables::types_test::stores(crate::tables::types_test::pool::new(Off), Off);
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
    let slot = match filler.filled() {
        Ok(validated) => validated,
        Err(error) => panic!("filled failed: {error:?}"),
    };
    let map_words = [Half::from(50), Half::from(60)];
    store.bind_words(&slot, {
        crate::tables::types_test::table().word_map(
            WordRenumbering(&map_words),
            crate::tables::types_test::table().reserved_words(CellWord::from(12_u64)),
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
    let stores = crate::tables::types_test::stores(crate::tables::types_test::pool::new(Off), Off);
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
    let slot = match filler.filled() {
        Ok(validated) => validated,
        Err(error) => panic!("filled failed: {error:?}"),
    };
    let mut reserved = crate::tables::types_test::table().reserved_words(CellWord::from(12_u64));
    crate::tables::types_test::table().reserve(&mut reserved, unknown_23, CellWord::from(214_u64));
    let dict = [Half::from(500)];
    store.bind_words(
        &slot,
        crate::tables::types_test::table().word_map(WordRenumbering(&dict), reserved),
    );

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
    let stores = crate::tables::types_test::stores(crate::tables::types_test::pool::new(Off), Off);
    let mut store = stores.worker(WorkerShare(Count::from(1)));
    let shape = test_shape(&[("sym", CellKind::Symbol), ("node", CellKind::Node)]);
    let prepared = store.prepare(&shape);

    let node_a = test_node(4, 3);
    let node_b = test_node(5, 3);

    let mut fill_a = store.write_filled(&prepared);
    fill_a.column(vec![CellWord::from(0_u64)]);
    fill_a.column(vec![node_a]);
    let slot_a = match fill_a.filled() {
        Ok(slot) => slot,
        Err(error) => panic!("slot_a failed: {error:?}"),
    };

    let mut fill_b = store.write_filled(&prepared);
    fill_b.column(vec![CellWord::from(0_u64)]);
    fill_b.column(vec![node_b]);
    let slot_b = match fill_b.filled() {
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
            if store.words_bound(slot) == ryo_table::table::types::WordBinding::Unbound {
                store.bind_words(slot, {
                    calls.set(calls.get() + 1);
                    crate::tables::types_test::table().word_map(
                        WordRenumbering(&[mapped_sym]),
                        crate::tables::types_test::table().reserved_words(CellWord::from(9_u64)),
                    )
                });
            }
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
        unequal.filled().err(),
        Some(TableError::UnequalColumnLengths)
    );

    let mut narrow = store.write_filled(&prepared);
    narrow.column(vec![CellWord::from(1_u64)]);
    assert_eq!(
        narrow.filled().err(),
        Some(TableError::WrongColumnCount {
            filled: Count::from(1),
            shape: Count::from(2),
        })
    );
}

#[test]
fn real_fact_access_borrows_the_submitted_buffer() {
    let stores = crate::tables::types_test::stores(crate::tables::types_test::pool::new(Off), Off);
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
        let slot = match filler.filled() {
            Ok(validated) => validated,
            Err(error) => panic!("filled failed: {error:?}"),
        };
        let table = store.bound(&slot);
        let reader = store.read(&table);
        let col = reader.column(ColumnNumber::from(0));

        let ryo_table::table::types::DirectSlice::Contiguous(slice) = col.direct_slice() else {
            panic!("expected a direct cursor")
        };
        assert_eq!(slice.as_ptr(), submitted_ptr);
        assert_eq!(slice.len(), count);

        for idx in 0..count {
            let row = RowNumber::from(u32::try_from(idx).expect("idx fits u32"));
            let expected = CellWord::from(u64::try_from(idx).expect("idx fits u64"));
            assert_eq!(reader.cell(row, ColumnNumber::from(0)), expected);
            assert_eq!(col.at(row), expected);
        }

        let inner = table.inner.as_deref().expect("filled table attached");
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
    let owned_inner = owned.inner.as_deref().expect("owned table attached");
    let owned_ptr = match &owned_inner.storage {
        TableStorage::Owned(data) => data.columns[0].as_ptr(),
        other @ (TableStorage::Filled(_) | TableStorage::Population(_)) => {
            panic!("expected TableStorage::Owned, got {other:?}");
        }
    };
    let ryo_table::table::types::DirectSlice::Contiguous(slice) = col.direct_slice() else {
        panic!("expected a direct cursor")
    };
    assert_eq!(slice.as_ptr(), owned_ptr);
    assert_eq!(slice.len(), 3);
    assert_eq!(
        reader.cell(RowNumber::from(1), ColumnNumber::from(0)),
        CellWord::from(2_u64)
    );
    assert_eq!(col.at(RowNumber::from(2)), CellWord::from(3_u64));
}

use ryo_table::fill_writer::interface::FillWriterServicePort as _;
use ryo_table::table::interface::TableServicePort as _;

#[test]
fn distinguishes_borrowed_raw_cells_from_their_worker_view() {
    let context = crate::tables::types_test::context(
        crate::tables::types_test::pool::new(Off),
        std::rc::Rc::default(),
    );
    check_isolation(context.as_ref());
    check(&super::factory::new(Off), &context);
}

fn check_isolation<C>(_: &C)
where
    C: super::super::worker_table::interface::WorkerTableServicePort,
{
    use crate::tables::types_test::WorkerLocal as _;
    use std::marker::PhantomData;
    PhantomData::<super::service::WorkerReader<'_, C>>.require_local();
}

fn check<C>(
    service: &impl super::interface::WorkerReaderServicePort<
        C,
        Table = super::super::worker_table::interface::WorkerTable<C>,
    >,
    context: &std::rc::Rc<C>,
) where
    C: super::super::worker_table::interface::WorkerTableServicePort<Kit = Off>,
{
    use super::super::kept_indexes::interface::KeptIndexesServicePort as _;
    use super::super::worker_column::types::ColumnCache;
    use super::super::worker_table::types::FilledInner;
    use ryo_table::table::types::MatchedRows;
    use ryo_table::table_read::interface::TableReadServicePort as _;
    let shape = test_shape(&[("node", CellKind::Node)]);
    let filled = std::rc::Rc::new(FilledInner {
        shape,
        rows: 3.into(),
        columns: vec![vec![test_node(2, 7), test_node(2, 9), test_node(2, 7)]],
        word_map: std::cell::OnceCell::new(),
        cache: ColumnCache::from(Count::from(1)),
        indexes: context.indexes().new_kept(1.into()),
    });
    let table = context.wrap_filled(std::rc::Rc::clone(&filled));
    let raw_second = test_node(2, 9);
    let own_second = CellWord::from(9_u64);
    assert_eq!(service.raw(&filled).width(), Count::from(1));
    assert_eq!(service.raw(&filled).rows(), RowCount::from(3));
    assert_eq!(service.raw(&filled).kind(0.into()), CellKind::Node);
    assert_eq!(
        service.raw(&filled).cell(0.into(), 0.into()),
        test_node(2, 7)
    );
    assert_eq!(
        service.raw(&filled).column(0.into()).at(1.into()),
        raw_second
    );
    assert_eq!(service.open(&table).width(), Count::from(1));
    assert_eq!(service.open(&table).rows(), RowCount::from(3));
    assert_eq!(service.open(&table).kind(0.into()), CellKind::Node);
    assert_eq!(
        service.open(&table).cell(0.into(), 0.into()),
        CellWord::from(7_u64)
    );
    assert_eq!(
        service.open(&table).column(0.into()).at(1.into()),
        own_second
    );
    // A missing column and a missing row must both use the null sentinel.
    assert_eq!(
        service.raw(&filled).column(1.into()).at(0.into()),
        NULL_WORD
    );
    assert_eq!(
        service.open(&table).column(1.into()).at(0.into()),
        NULL_WORD
    );
    assert_eq!(
        service.raw(&filled).column(0.into()).at(3.into()),
        NULL_WORD
    );
    assert_eq!(
        service.open(&table).column(0.into()).at(3.into()),
        NULL_WORD
    );
    let expected = vec![RowNumber::from(0), RowNumber::from(2)];
    assert_eq!(
        service
            .open(&table)
            .find(0.into(), 7_u64.into())
            .collect::<Vec<_>>(),
        expected
    );
    let mut found = vec![RowNumber::from(1)];
    assert_ne!(found, expected);
    service
        .open(&table)
        .matching(0.into(), 7_u64.into(), &mut found);
    assert_eq!(found, expected);
    let absent = Vec::<RowNumber>::new();
    assert_ne!(found, absent);
    service
        .open(&table)
        .matching(0.into(), 11_u64.into(), &mut found);
    assert_eq!(found, absent);
    assert_eq!(
        service.open(&table).rows_of(0.into(), 7_u64.into()),
        MatchedRows(&expected)
    );
    let expected_sizes = vec![RowCount::from(3)];
    assert_eq!(
        service
            .pieces(&table, 0.into(), 7_u64.into())
            .map(|piece| piece.rows())
            .collect::<Vec<_>>(),
        expected_sizes
    );
    let expected_cells = vec![CellWord::from(9_u64)];
    assert_eq!(
        service
            .pieces(&table, 0.into(), 7_u64.into())
            .map(|piece| piece.cell(1.into(), 0.into()))
            .collect::<Vec<_>>(),
        expected_cells
    );
}
