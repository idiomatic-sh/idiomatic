//! Behavioral proofs of `worker_room::service` piece caching, empty pack caching, and postings.

use super::types::WorkerRoom;
use crate::tables::concepts::packed_table::types::{HomeFile, PackedTable};
use crate::tables::concepts::packed_words::types::StoredWords;
use crate::tables::concepts::packed_words::types::Words;
use crate::tables::constants::NULL_WORD;
use crate::tables::types_test::test_shape;
use instrumentation::Off;

use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::Count;
use ryo_table::table::types::PackedColumn;
use ryo_table::table::types::RowCount;
use ryo_table::table::types::RowNumber;
use ryo_table::table_read::interface::TableReadServicePort as _;
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use std::rc::Rc;
use std::sync::Arc;

#[test]
fn empty_packed_and_piece_block_share_canonical_allocations() {
    let room = Rc::new(WorkerRoom::default());
    let rooms = crate::tables::concepts::worker_room::factory::new(Rc::clone(&room), Off);
    assert_eq!(rooms.share_room().room_id, room.room_id);
    let decl = test_shape(&[("v", CellKind::Number)]);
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
    drop(crate::tables::concepts::distinct::types::SharedKeyVec {
        room: Rc::clone(&room),
        len: Count::from(scratch.len()),
        words: std::cell::RefCell::new(scratch),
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
    store: &mut impl ryo_table::worker_tables::interface::WorkerTablesServicePort<
        Packed = PackedTable,
        Prepared = crate::tables::concepts::prepared_shape::types::PreparedShape,
    >,
    prepared: &crate::tables::concepts::prepared_shape::types::PreparedShape,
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
    let stores = crate::tables::types_test::stores(crate::tables::types_test::pool::new(Off), Off);
    let mut store = stores.worker(WorkerShare(Count::from(1)));
    let shape = test_shape(&[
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
    let stores = crate::tables::types_test::stores(crate::tables::types_test::pool::new(Off), Off);
    let mut store = stores.worker(WorkerShare(Count::from(1)));
    let shape = test_shape(&[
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

    let room = Rc::new(WorkerRoom::default());
    let rooms = crate::tables::concepts::worker_room::factory::new(Rc::clone(&room), Off);
    assert_eq!(rooms.share_room().room_id, room.room_id);
    let block = rooms.piece_block(&packed);
    assert_eq!(
        rooms
            .rows_of_piece(&block, ColumnNumber::from(3), CellWord::from(40_u64))
            .0,
        &[RowNumber::from(0), RowNumber::from(2)]
    );
}

use crate::tables::concepts::worker_room::interface::WorkerRoomServicePort as _;

#[test]
fn room_scopes_stamps_and_per_piece_offsets() {
    let probe = crate::tables::types_test::SpanProbe::default();
    check(
        &super::factory::new(
            Rc::new(WorkerRoom {
                room_id: super::types::RoomId(17),
                ..WorkerRoom::default()
            }),
            Clone::clone(&probe),
        ),
        &probe,
    );
}
fn check(
    service: &impl super::interface::WorkerRoomServicePort<Start = instrumentation::PointName>,
    probe: &crate::tables::types_test::SpanProbe,
) {
    use crate::tables::concepts::packed_words::types::SequenceNumber;
    use crate::tables::types::StorePoint;
    use instrumentation::{MeasurementCount, count_literal, point_literal};
    use ryo_table::table::types::MatchedRows;
    assert_eq!(
        service.enter(StorePoint::ReaderMatching),
        point_literal(b"store.reader.matching")
    );
    let matches = point_literal(b"store.reader.matching");
    let expected_matches = Some((
        point_literal(b"store.reader.matching"),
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
        point_literal(b"store.writer.gather"),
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
    let room = service.share_room();
    assert_eq!(service.next_stamp().seq, SequenceNumber(0));
    assert_eq!(service.next_packed_id().seq, SequenceNumber(1));
    assert_eq!(service.next_words_id().seq, SequenceNumber(2));
    assert_eq!(service.share_room().room_id, super::types::RoomId(17));
    assert_eq!(room.next_id.get(), SequenceNumber(3));
    let shape = test_shape(&[("v", CellKind::Number)]);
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
