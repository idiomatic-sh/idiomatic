//! Single stack of spare buffers for store tests. There are no size classes or worker registry.
use instrumentation::{Instruments, MeasurementCount};
use ryo_table::column_pool::interface::ColumnPoolServicePort;
use ryo_table::column_pool::types::PoolColumns;
use ryo_table::table::types::{CellWord, Count, RowCount};
use ryo_table::tables::types::WorkerShare;
use std::fmt::{Debug, Formatter, Result as FmtResult};
use std::sync::{Arc, Mutex, PoisonError};

/// Create a pool whose calls are visible to the store's recorder.
pub(crate) fn new(kit: impl Instruments) -> impl ColumnPoolServicePort + Eq + Debug {
    Stack {
        kit,
        spare: Arc::default(),
    }
}

/// Recycle spare columns without modeling production size classes.
#[derive(Clone)]
struct Stack<I> {
    /// Test recorder.
    kit: I,
    /// Cleared on the next acquisition.
    spare: Arc<Mutex<Vec<Vec<CellWord>>>>,
}

// Clones share the same spare stack. Distinct empty stacks are not interchangeable.
impl<I> PartialEq for Stack<I> {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.spare, &other.spare)
    }
}
impl<I> Eq for Stack<I> {}

impl<I> Debug for Stack<I> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct("Stack")
            .field("spare", &Arc::as_ptr(&self.spare))
            .finish_non_exhaustive()
    }
}

/// Record both cardinalities of a batch.
fn counts(input: usize, output: usize) -> [MeasurementCount; 2] {
    [
        MeasurementCount {
            name: instrumentation::count_literal(b"rows_in"),
            value: u64::try_from(input).unwrap_or(u64::MAX).into(),
        },
        MeasurementCount {
            name: instrumentation::count_literal(b"rows_out"),
            value: u64::try_from(output).unwrap_or(u64::MAX).into(),
        },
    ]
}

impl<I: Instruments> ColumnPoolServicePort for Stack<I> {
    type Share = Count;
    fn share(&self, share: WorkerShare) -> Count {
        let start = self
            .kit
            .enter(instrumentation::point_literal(b"store.pool.share"));
        let workers = usize::from(share.0).max(1);
        let limit = (1_usize << 22_u32) / workers;
        self.kit.leave(start, &counts(workers, limit));
        Count::from(limit)
    }
    fn for_share(&self, _: &Count) -> Self {
        self.clone()
    }
    fn list(&self, columns: Count) -> PoolColumns {
        let start = self
            .kit
            .enter(instrumentation::point_literal(b"store.pool.list"));
        let batch = PoolColumns(Vec::with_capacity(usize::from(columns)));
        self.kit
            .leave(start, &counts(usize::from(columns), batch.0.capacity()));
        batch
    }
    fn take(&self, room: RowCount, columns: Count, into: &mut PoolColumns) {
        let start = self
            .kit
            .enter(instrumentation::point_literal(b"store.pool.take"));
        let mut spare = self.spare.lock().unwrap_or_else(PoisonError::into_inner);
        for _ in 0..usize::from(columns) {
            let mut col = spare.pop().unwrap_or_default();
            col.clear();
            col.reserve_exact(usize::from(room));
            into.0.push(col);
        }
        self.kit
            .leave(start, &counts(usize::from(room), usize::from(columns)));
    }
    fn take_retained(&self, room: RowCount, columns: Count, into: &mut PoolColumns) -> Count {
        let start = self
            .kit
            .enter(instrumentation::point_literal(b"store.pool.take"));
        let n = usize::from(columns);
        into.0
            .extend(std::iter::repeat_with(|| Vec::with_capacity(usize::from(room))).take(n));
        self.kit.leave(start, &counts(usize::from(room), n));
        Count::from(usize::from(room) * n)
    }
    fn recharge_retained(&self, _: Count, next: Count) -> Count {
        next
    }
    fn give(&self, columns: PoolColumns) {
        if columns.0.is_empty() {
            return;
        }
        let start = self
            .kit
            .enter(instrumentation::point_literal(b"store.pool.give"));
        let values = counts(columns.0.len(), columns.0.iter().map(Vec::capacity).sum());
        self.spare
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend(columns.0);
        self.kit.leave(start, &values);
    }
    fn give_retained(&self, _: Count, columns: PoolColumns) {
        self.give(columns);
    }
}
