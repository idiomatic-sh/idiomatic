//! Behavioral proofs of `worker_room::service` piece caching, empty pack caching, and postings.

use super::service::{
    empty_packed, find_in_piece, piece_block, return_key_scratch, take_key_scratch,
};
use super::types::WorkerRoom;
use crate::tables::concepts::packed_table::types::{HomeFile, PackedTable};
use crate::tables::concepts::packed_words::service::pack_slice;
use crate::tables::types_test::test_shape;
use instrumentation::Off;
use ryo_table::{CellKind, CellWord, ColumnNumber, RowCount, RowHit, RowNumber};
use std::rc::Rc;
use std::sync::Arc;

#[test]
fn empty_packed_and_piece_block_share_canonical_allocations() {
    let room = WorkerRoom::default();
    let decl = test_shape(&[("v", CellKind::Number)]);
    let e1 = empty_packed(&room, &decl);
    let e2 = empty_packed(&room, &decl);
    assert!(Arc::ptr_eq(e1.columns(), e2.columns()));

    let words = Arc::new(pack_slice(&[
        CellWord::from(30_u64),
        CellWord::from(10_u64),
        CellWord::from(30_u64),
    ]));
    let packed = PackedTable::from_parts(decl, RowCount::from(3), HomeFile(1), Arc::from([words]));
    let b1 = piece_block(&room, &packed);
    let b2 = piece_block(&room, &packed);
    assert!(Rc::ptr_eq(&b1, &b2));

    let mut hits = Vec::new();
    let _hit: RowHit = find_in_piece(
        &b1,
        ColumnNumber::from(0_u32),
        CellWord::from(30_u64),
        &Off,
        |row| {
            hits.push(row);
            RowHit::Miss
        },
    );
    assert_eq!(hits, vec![RowNumber::from(0_u32), RowNumber::from(2_u32)]);

    let mut scratch = Vec::with_capacity(8);
    scratch.push(CellWord::from(1_u64));
    let ptr = scratch.as_ptr();
    return_key_scratch(&room, scratch);
    let reused = take_key_scratch(&room);
    assert_eq!(reused.as_ptr(), ptr);
    assert_eq!(reused.len(), 0);
}
