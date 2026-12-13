//! Behavioral proofs for `PoolColumns`.

use super::types::PoolColumns;
use crate::column_pool::interface::ColumnBatch as _;
use crate::column_pool::interface::ColumnBuffers as _;
use ryo_table::{CellWord, Count, RowCount};

#[test]
fn pool_columns_with_capacity_and_take_from_reuse_donor_buffers() {
    let mut donor = PoolColumns::from_vec(vec![vec![CellWord::from(7_u64); 16]]);
    let donor_ptr = donor.as_mut_vec()[0].as_ptr();
    let mut target = PoolColumns::with_capacity(Count::from(2));
    target.take_from(&mut donor, RowCount::from(8), Count::from(2));
    let taken = target.into_vec();
    assert_eq!(taken.len(), 2);
    assert_eq!(taken[0].len(), 0);
    assert_eq!(taken[0].as_ptr(), donor_ptr);
    assert!(taken[1].capacity() >= 8);
}
