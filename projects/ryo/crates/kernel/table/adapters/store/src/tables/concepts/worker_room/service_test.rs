//! Behavioral proofs of `worker_room::service` piece caching, empty pack caching, and postings.

use super::service::RoomService;
use super::types::WorkerRoom;
use crate::column_pool::service::ColumnPoolService;
use crate::tables::concepts::packed_table::types::{HomeFile, PackedTable};
use crate::tables::concepts::packed_words::service::pack_slice;
use crate::tables::concepts::packed_words::types::StoredWords;
use crate::tables::concepts::stores::types::Stores;
use crate::tables::constants::NULL_WORD;
use crate::tables::types_test::test_shape;
use instrumentation::Off;
use ryo_table::{
    CellKind, CellWord, ColumnNumber, Count, PackTables as _, PackedColumn, RowCount, RowHit,
    RowNumber, StoreFactory as _, TableRead as _, TableWrite as _, Tables as _, WorkerShare,
};
use std::rc::Rc;
use std::sync::Arc;

#[test]
fn empty_packed_and_piece_block_share_canonical_allocations() {
    let room = Rc::new(WorkerRoom::default());
    let rooms = RoomService::new(Rc::clone(&room), Off);
    let decl = test_shape(&[("v", CellKind::Number)]);
    let e1 = rooms.empty_packed(&decl);
    let e2 = rooms.empty_packed(&decl);
    assert!(Arc::ptr_eq(e1.columns(), e2.columns()));

    let words = Arc::new(StoredWords::standalone(pack_slice(&[
        CellWord::from(30_u64),
        CellWord::from(10_u64),
        CellWord::from(30_u64),
    ])));
    let packed = PackedTable::from_parts(decl, RowCount::from(3), HomeFile(1), Arc::from([words]));
    let b1 = rooms.piece_block(&packed);
    let b2 = rooms.piece_block(&packed);
    assert!(Rc::ptr_eq(&b1, &b2));

    let mut hits = Vec::new();
    let _hit: RowHit = rooms.find_in_piece(
        &b1,
        ColumnNumber::from(0_u32),
        CellWord::from(30_u64),
        |row| {
            hits.push(row);
            RowHit::Miss
        },
    );
    assert_eq!(hits, vec![RowNumber::from(0_u32), RowNumber::from(2_u32)]);

    let mut scratch = Vec::with_capacity(8);
    scratch.push(CellWord::from(1_u64));
    let ptr = scratch.as_ptr();
    room.return_key_scratch(scratch);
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
    store: &mut crate::tables::concepts::store::types::Store<ColumnPoolService<Off>, Off>,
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
    let stores = Stores::new(ColumnPoolService::new(Off), Off);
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
    let _outer: RowHit = piece1.find(ColumnNumber::from(3), CellWord::from(40_u64), |outer| {
        let _inner: RowHit = piece1.find(ColumnNumber::from(2), CellWord::from(100_u64), |inner| {
            let _cross: RowHit = piece2.find(ColumnNumber::from(4), full_hi, |cross| {
                pairs.push((outer, inner, cross));
                RowHit::Miss
            });
            RowHit::Miss
        });
        RowHit::Miss
    });
    assert_eq!(pairs.len(), 8);
}

#[test]
fn piece_rows_of_matches_every_encoding() {
    let stores = Stores::new(ColumnPoolService::new(Off), Off);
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
    let rooms = RoomService::new(Rc::clone(&room), Off);
    let block = rooms.piece_block(&packed);
    assert_eq!(
        rooms
            .rows_of_piece(&block, ColumnNumber::from(3), CellWord::from(40_u64))
            .0,
        &[RowNumber::from(0), RowNumber::from(2)]
    );
}

#[test]
fn worker_room_with_share_scales_retained_caps() {
    let single = WorkerRoom::with_share(WorkerShare(Count::from(1)));
    let ten = WorkerRoom::with_share(WorkerShare(Count::from(10)));

    assert!(ten.max_key_scratch() < single.max_key_scratch());
    assert!(ten.max_key_scratch_cap() < single.max_key_scratch_cap());
    assert!(ten.max_distinct_scratch_cap() < single.max_distinct_scratch_cap());
    assert!(ten.max_index_spare_rows() < single.max_index_spare_rows());
    assert!(ten.max_fill_spare_cap() < single.max_fill_spare_cap());

    // Oversized key_scratch returned to a 10-worker room is dropped rather than hoarded.
    let oversized = Vec::with_capacity(usize::from(ten.max_key_scratch_cap()) + 64);
    let ptr = oversized.as_ptr();
    ten.return_key_scratch(oversized);
    let rooms = RoomService::new(Rc::new(ten), Off);
    let fresh = rooms.take_key_scratch();
    assert_ne!(fresh.as_ptr(), ptr);
    assert_eq!(fresh.capacity(), 0);
}
