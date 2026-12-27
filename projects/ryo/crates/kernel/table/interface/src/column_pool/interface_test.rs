//! Exercise the column transfer contract from a worker's point of view.
use super::interface::ColumnPoolServicePort;
use super::types::PoolColumns;
use crate::{
    table::types::{Count, RowCount},
    tables::types::WorkerShare,
};
use std::sync::{Arc, Mutex};

#[derive(Clone)]
struct Pool(Arc<Mutex<PoolColumns>>);

impl ColumnPoolServicePort for Pool {
    type Share = WorkerShare;
    fn share(&self, share: WorkerShare) -> WorkerShare {
        share
    }
    fn for_share(&self, share: &WorkerShare) -> Self {
        assert!(usize::from(share.0) > 0);
        self.clone()
    }
    fn list(&self, columns: Count) -> PoolColumns {
        PoolColumns(Vec::with_capacity(columns.into()))
    }
    fn take(&self, room: RowCount, columns: Count, into: &mut PoolColumns) {
        let mut pool = self.0.lock().expect("pool");
        for _ in 0..usize::from(columns) {
            let mut words = pool.0.pop().unwrap_or_default();
            words.clear();
            words.reserve(room.into());
            into.0.push(words);
        }
    }
    fn take_retained(&self, room: RowCount, columns: Count, into: &mut PoolColumns) -> Count {
        into.0.extend(
            std::iter::repeat_with(|| Vec::with_capacity(room.into())).take(columns.into()),
        );
        (usize::from(room) * usize::from(columns)).into()
    }
    fn recharge_retained(&self, previous: Count, next: Count) -> Count {
        assert!(previous <= next);
        next
    }
    fn give(&self, mut columns: PoolColumns) {
        self.0.lock().expect("pool").0.append(&mut columns.0);
    }
    fn give_retained(&self, retained_cells: Count, columns: PoolColumns) {
        assert_eq!(
            usize::from(retained_cells),
            columns.0.iter().map(Vec::capacity).sum::<usize>()
        );
        self.give(columns);
    }
}
#[test]
fn pooled_columns_transfer_their_capacity_and_drop_old_values() {
    let pool = Pool(Arc::new(Mutex::new(PoolColumns::empty())));
    let share = pool.share(WorkerShare(1.into()));
    let worker = pool.for_share(&share);
    let mut data = worker.list(1.into());
    let charge = worker.take_retained(8.into(), 1.into(), &mut data);
    data.0[0].push(37.into());
    let address = data.0[0].as_ptr();
    worker.give_retained(worker.recharge_retained(charge, 8.into()), data);
    let mut reused = pool.list(1.into());
    pool.take(4.into(), 1.into(), &mut reused);
    assert_eq!(reused.0[0].as_ptr(), address);
    assert_eq!(reused.0[0].len(), 0);
    pool.give(reused);
}
