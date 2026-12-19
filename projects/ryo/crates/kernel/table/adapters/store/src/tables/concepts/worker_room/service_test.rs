//! Behavioral proofs of `worker_room::service` piece caching, empty pack caching, and postings.
use super::interface::WorkerRoomServicePort;
use crate::tables::concepts::distinct::types::SharedKeyVec;
use crate::tables::concepts::packed_table::types::{HomeFile, PackedTable};
use crate::tables::concepts::packed_words::types::{SequenceNumber, StoredWords, Words};
use crate::tables::concepts::prepared_shape::types::PreparedShape;
use crate::tables::constants::NULL_WORD;
use crate::tables::types::StorePoint;
use crate::tables::types_test;
use crate::tables::types_test::SpanProbe;
use instrumentation::{MeasurementCount, Off, PointName, count_literal};
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{
    CellKind, CellWord, Count, MatchedRows, PackedColumn, RowCount, RowNumber,
};
use ryo_table::table_read::interface::TableReadServicePort as _;
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
use std::rc::Rc;
use std::sync::Arc;

#[test]
fn empty_packed_and_piece_block_share_canonical_allocations() {
    let rooms =
        crate::tables::concepts::worker_room::factory::new(WorkerShare(Count::from(1)), Off);
    let decl = types_test::test_shape(&[("v", CellKind::Number)]);
    let e1 = rooms.empty_packed(&decl);
    let e2 = rooms.empty_packed(&decl);
    assert!(Arc::ptr_eq(&e1.columns, &e2.columns));

    let words = Arc::new(StoredWords::standalone(Words::from(
        &[
            CellWord::from(30_u64),
            CellWord::from(10_u64),
            CellWord::from(30_u64),
        ][..],
    )));
    let packed = PackedTable::from_parts(decl, RowCount::from(3), HomeFile(1), Arc::from([words]));
    let b1 = rooms.piece_block(&packed);
    let b2 = rooms.piece_block(&packed);
    assert!(Rc::ptr_eq(&b1, &b2));

    let hits = rooms.rows_of_piece(&b1, 0.into(), 30.into()).0;
    assert_eq!(hits, vec![RowNumber::from(0_u32), RowNumber::from(2_u32)]);

    let mut scratch = Vec::with_capacity(8);
    scratch.push(CellWord::from(1_u64));
    let ptr = scratch.as_ptr();
    let budgets = rooms.budgets();
    drop(SharedKeyVec {
        scratch: rooms.share_key_scratch(),
        len: Count::from(scratch.len()),
        words: scratch,
        max_vectors: budgets.key_scratch,
        max_capacity: budgets.key_scratch_cap,
    });
    let reused = rooms.take_key_scratch();
    assert_eq!(reused.as_ptr(), ptr);
    assert_eq!(reused.len(), 0);

    // Dropping all strong PieceBlock references releases the cached weak entry immediately.
    drop(b1);
    drop(b2);
    let b3 = rooms.piece_block(&packed);
    assert_eq!(b3.rows, RowCount::from(3));
}

/// Builds a 5-column packed block covering Constant, Sequence, Ordered, Unsorted, and Full encodings.
fn multi_encoding_packed(
    store: &mut impl WorkerTablesServicePort<Packed = PackedTable, Prepared = PreparedShape>,
    prepared: &PreparedShape,
) -> (PackedTable, CellWord) {
    let mut writer = store.write(prepared, RowCount::from(4));
    let full_hi = CellWord::from(1_u64 << 44_u32);
    writer.row(&[
        CellWord::from(7_u64),
        CellWord::from(10_u64),
        CellWord::from(100_u64),
        CellWord::from(40_u64),
        full_hi,
    ]);
    writer.row(&[
        CellWord::from(7_u64),
        CellWord::from(11_u64),
        CellWord::from(100_u64),
        CellWord::from(20_u64),
        NULL_WORD,
    ]);
    writer.row(&[
        CellWord::from(7_u64),
        CellWord::from(12_u64),
        CellWord::from(105_u64),
        CellWord::from(40_u64),
        CellWord::from(5_u64),
    ]);
    writer.row(&[
        CellWord::from(7_u64),
        CellWord::from(13_u64),
        CellWord::from(120_u64),
        CellWord::from(30_u64),
        full_hi,
    ]);
    let table = writer.finish();
    let packed = match store.pack(
        &table,
        CellWord::from(1_u64),
        core::iter::repeat_with(|| PackedColumn::Original).take(5),
    ) {
        Ok(block) => block,
        Err(error) => panic!("pack failed: {error:?}"),
    };
    (packed, full_hi)
}

#[test]
fn nested_find_on_population_piece_does_not_panic() {
    let stores = types_test::stores(types_test::pool::new(Off), Off);
    let mut store = stores.worker(WorkerShare(Count::from(1)));
    let shape = types_test::test_shape(&[
        ("const_col", CellKind::Number),
        ("seq_col", CellKind::Number),
        ("ord_col", CellKind::Number),
        ("unsorted_col", CellKind::Number),
        ("full_col", CellKind::Number),
    ]);
    let prepared = store.prepare(&shape);
    let (packed, full_hi) = multi_encoding_packed(&mut store, &prepared);
    let pop1 = match store.population(&prepared, &[&packed]) {
        Ok(pop) => pop,
        Err(error) => panic!("population 1 failed: {error:?}"),
    };
    let pop2 = match store.population(&prepared, &[&packed]) {
        Ok(pop) => pop,
        Err(error) => panic!("population 2 failed: {error:?}"),
    };
    let piece1 = store
        .pieces(&pop1, ColumnNumber::from(3), CellWord::from(40_u64))
        .next()
        .expect("piece 1");
    let piece2 = store
        .pieces(&pop2, ColumnNumber::from(3), CellWord::from(40_u64))
        .next()
        .expect("piece 2");
    let mut pairs = Vec::new();
    for outer in piece1.find(3.into(), 40.into()) {
        for inner in piece1.find(2.into(), 100.into()) {
            for cross in piece2.find(4.into(), full_hi) {
                pairs.push((outer, inner, cross));
            }
        }
    }
    assert_eq!(pairs.len(), 8);
}

#[test]
fn piece_rows_of_matches_every_encoding() {
    let stores = types_test::stores(types_test::pool::new(Off), Off);
    let mut store = stores.worker(WorkerShare(Count::from(1)));
    let shape = types_test::test_shape(&[
        ("const_col", CellKind::Number),
        ("seq_col", CellKind::Number),
        ("ord_col", CellKind::Number),
        ("unsorted_col", CellKind::Number),
        ("full_col", CellKind::Number),
    ]);
    let prepared = store.prepare(&shape);
    let (packed, full_hi) = multi_encoding_packed(&mut store, &prepared);
    let pop = match store.population(&prepared, &[&packed]) {
        Ok(pop) => pop,
        Err(error) => panic!("population failed: {error:?}"),
    };
    let piece = store
        .pieces(&pop, ColumnNumber::from(3), CellWord::from(40_u64))
        .next()
        .expect("piece");

    assert_eq!(
        piece
            .rows_of(ColumnNumber::from(0), CellWord::from(7_u64))
            .0,
        &[
            RowNumber::from(0),
            RowNumber::from(1),
            RowNumber::from(2),
            RowNumber::from(3)
        ]
    );
    assert_eq!(
        piece
            .rows_of(ColumnNumber::from(0), CellWord::from(8_u64))
            .0,
        []
    );
    assert_eq!(
        piece
            .rows_of(ColumnNumber::from(1), CellWord::from(12_u64))
            .0,
        &[RowNumber::from(2)]
    );
    assert_eq!(
        piece
            .rows_of(ColumnNumber::from(2), CellWord::from(100_u64))
            .0,
        &[RowNumber::from(0), RowNumber::from(1)]
    );
    assert_eq!(
        piece
            .rows_of(ColumnNumber::from(3), CellWord::from(40_u64))
            .0,
        &[RowNumber::from(0), RowNumber::from(2)]
    );
    assert_eq!(
        piece.rows_of(ColumnNumber::from(4), full_hi).0,
        &[RowNumber::from(0), RowNumber::from(3)]
    );

    let rooms =
        crate::tables::concepts::worker_room::factory::new(WorkerShare(Count::from(1)), Off);
    let block = rooms.piece_block(&packed);
    assert_eq!(
        rooms
            .rows_of_piece(&block, ColumnNumber::from(3), CellWord::from(40_u64))
            .0,
        &[RowNumber::from(0), RowNumber::from(2)]
    );
}

#[test]
fn room_scopes_stamps_and_per_piece_offsets() {
    let probe = SpanProbe::default();
    check(
        &super::factory::new(WorkerShare(Count::from(1)), Clone::clone(&probe)),
        &probe,
    );
}

#[test]
fn worker_room_share_scales_retained_caps_and_drops_oversized_key_scratch() {
    let single = super::factory::new(WorkerShare(Count::from(1)), Off).budgets();
    let ten_room = super::factory::new(WorkerShare(Count::from(10)), Off);
    let ten = ten_room.budgets();
    let huge = super::factory::new(WorkerShare(Count::from(10_000)), Off).budgets();
    let zero = super::factory::new(WorkerShare(Count::from(0)), Off).budgets();

    assert_eq!(zero.key_scratch, single.key_scratch);
    assert!(ten.key_scratch < single.key_scratch);
    assert!(ten.key_scratch_cap < single.key_scratch_cap);
    assert!(ten.distinct_scratch_cap < single.distinct_scratch_cap);
    assert!(ten.fill_spare_cap < single.fill_spare_cap);

    assert!(usize::from(huge.key_scratch) >= 2_usize);
    assert!(usize::from(huge.key_scratch_cap) >= 4_096_usize);
    assert!(usize::from(huge.distinct_scratch_cap) >= 4_096_usize);
    assert!(usize::from(huge.fill_spare_cap) >= 4_096_usize);

    // Oversized key_scratch returned to a 10-worker room is dropped rather than hoarded.
    let oversized = Vec::with_capacity(usize::from(ten.key_scratch_cap) + 64_usize);
    let ptr = oversized.as_ptr();
    drop(SharedKeyVec {
        scratch: ten_room.share_key_scratch(),
        len: Count::from(0),
        words: oversized,
        max_vectors: ten.key_scratch,
        max_capacity: ten.key_scratch_cap,
    });
    let fresh = ten_room.take_key_scratch();
    assert_ne!(fresh.as_ptr(), ptr);
    assert_eq!(fresh.capacity(), 0_usize);
}
fn check(service: &impl WorkerRoomServicePort<Start = PointName>, probe: &SpanProbe) {
    assert_eq!(
        service.enter(StorePoint::ReaderMatching),
        instrumentation::point_literal(b"store.reader.matching")
    );
    let matches = instrumentation::point_literal(b"store.reader.matching");
    let expected_matches = Some((
        instrumentation::point_literal(b"store.reader.matching"),
        vec![MeasurementCount {
            name: count_literal(b"rows_out"),
            value: 3_u64.into(),
        }],
    ));
    assert_ne!(probe.last(), expected_matches);
    service.leave_matches(matches, 3.into());
    assert_eq!(probe.last(), expected_matches);
    let rows = service.enter(StorePoint::WriterGather);
    let expected_rows = Some((
        instrumentation::point_literal(b"store.writer.gather"),
        vec![
            MeasurementCount {
                name: count_literal(b"rows_in"),
                value: 5_u64.into(),
            },
            MeasurementCount {
                name: count_literal(b"rows_out"),
                value: 2_u64.into(),
            },
        ],
    ));
    assert_ne!(probe.last(), expected_rows);
    service.leave_rows(rows, 5.into(), 2.into());
    assert_eq!(probe.last(), expected_rows);
    let first = service.next_stamp();
    assert_eq!(first.seq, SequenceNumber(0));
    let packed_id = service.next_packed_id();
    assert_eq!(packed_id.seq, SequenceNumber(1));
    assert_eq!(packed_id.origin.0, first.room.0);
    let words_id = service.next_words_id();
    assert_eq!(words_id.seq, SequenceNumber(2));
    assert_eq!(words_id.origin.0, first.room.0);
    let next = service.next_stamp();
    assert_eq!(next.room, first.room);
    assert_eq!(next.seq, SequenceNumber(3));
    let shape = types_test::test_shape(&[("v", CellKind::Number)]);
    assert_eq!(service.intern_shape(&shape), shape);
    assert_eq!(service.empty_packed(&shape).rows, RowCount::from(0));
    assert_eq!(service.take_key_scratch(), Vec::<CellWord>::new());
    service.borrow_distinct().kept.push(2.into());
    assert_eq!(service.borrow_distinct().kept, vec![RowNumber::from(2)]);
    let column = StoredWords::standalone(Words::Sequence(17_u64.into()));
    let packed =
        PackedTable::from_parts(shape, 3.into(), HomeFile(1), Arc::from([Arc::new(column)]));
    let block = service.piece_block(&packed);
    assert_eq!(service.piece_block(&packed).rows, RowCount::from(3));
    assert_eq!(block.packed_id, packed.id);
    assert_eq!(
        service
            .find_in_piece(&block, 0.into(), 19_u64.into())
            .collect::<Vec<_>>(),
        vec![RowNumber::from(2)]
    );
    assert_eq!(
        service.rows_of_piece(&block, 0.into(), 18_u64.into()),
        MatchedRows(&[RowNumber::from(1)])
    );
}
