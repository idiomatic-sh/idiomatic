//! Unit tests for `WorkerWriter`, `FillWriter` and `ValidatedFill` type state.
use super::service::{FillWriter, WorkerWriter};
use super::types::{ValidatedFill, WriteState};
use crate::tables::concepts::kept_indexes::interface::KeptIndexesServicePort as _;
use crate::tables::concepts::worker_column::interface::WorkerColumnServicePort as _;
use crate::tables::concepts::worker_table::interface::WorkerTableServicePort as _;
use crate::tables::concepts::worker_table::types::FilledInner;
use crate::tables::types_test;
use instrumentation::Off;
use ryo_table::column_pool::interface::ColumnPoolServicePort as _;
use ryo_table::table::types::{CellKind, CellWord, Count, RowCount};
use ryo_table::table_fill::interface::TableFillServicePort;
use std::cell::{Cell, OnceCell};
use std::rc::Rc;

#[test]
fn writer_filler_and_validated_fill_accessors_hold_state() {
    let shape = types_test::test_shape(&[("x", CellKind::Number)]);
    let pool = types_test::pool::new(Off);
    let context = types_test::context(pool);
    let mut writer = WorkerWriter::from_parts(
        shape.clone(),
        Vec::new(),
        RowCount::from(0),
        Rc::clone(&context),
    );
    assert_eq!(writer.rows, RowCount::from(0));
    writer.rows = RowCount::from(2);
    writer.filled_columns = Count::from(1);
    assert_eq!(writer.filled_columns, Count::from(1));
    writer.state = WriteState::Finished;

    let mut filler = FillWriter::from_parts(
        shape.clone(),
        Vec::new(),
        Count::from(1),
        Rc::clone(&context),
    );
    let col = TableFillServicePort::take(&mut filler);
    TableFillServicePort::column(&mut filler, col);
    assert_eq!(filler.submitted.len(), 1);

    let populated = Rc::new(FilledInner {
        shape,
        rows: RowCount::from(0),
        columns: vec![Vec::new()],
        word_map: OnceCell::new(),
        cache: context.columns().new_cache(Count::from(1)),
        indexes: context.indexes().new_kept(Count::from(1)),
    });
    let table = context.wrap_filled(Rc::clone(&populated));
    let validated = ValidatedFill {
        filled: populated,
        table,
    };
    let cloned = validated.clone();
    assert!(std::ptr::eq(validated.as_ref(), cloned.as_ref()));
}

#[test]
fn validated_fill_drops_filled_before_table_so_release_sees_last_owner() {
    struct ObserveDrop {
        filled: Rc<FilledInner>,
        seen_on_drop: Rc<Cell<usize>>,
    }
    impl Drop for ObserveDrop {
        fn drop(&mut self) {
            self.seen_on_drop.set(Rc::strong_count(&self.filled));
        }
    }

    let shape = types_test::test_shape(&[("x", CellKind::Number)]);
    let pool = types_test::pool::new(Off);
    let context = types_test::context(pool.clone());

    let populated = Rc::new(FilledInner {
        shape: shape.clone(),
        rows: RowCount::from(1),
        columns: vec![vec![CellWord::from(7_u64)]],
        word_map: OnceCell::new(),
        cache: context.columns().new_cache(Count::from(1)),
        indexes: context.indexes().new_kept(Count::from(1)),
    });
    let seen = Rc::new(Cell::new(0));
    let validated = ValidatedFill {
        filled: Rc::clone(&populated),
        table: ObserveDrop {
            filled: populated,
            seen_on_drop: Rc::clone(&seen),
        },
    };
    assert_eq!(Rc::strong_count(&validated.filled), 2);
    drop(validated);
    assert_eq!(seen.get(), 1);

    // Also lock in real TableLease drop behavior: dropping ValidatedFill drops FilledInner and recycles its buffer.
    let mut column = Vec::with_capacity(8);
    column.push(CellWord::from(9_u64));
    let allocation = column.as_ptr();
    let real_filled = Rc::new(FilledInner {
        shape,
        rows: RowCount::from(1),
        columns: vec![column],
        word_map: OnceCell::new(),
        cache: context.columns().new_cache(Count::from(1)),
        indexes: context.indexes().new_kept(Count::from(1)),
    });
    let weak = Rc::downgrade(&real_filled);
    let table = context.wrap_filled(Rc::clone(&real_filled));
    let real_validated = ValidatedFill {
        filled: real_filled,
        table,
    };
    assert_eq!(weak.strong_count(), 2);
    drop(real_validated);
    assert_eq!(weak.strong_count(), 0);
    let mut recycled = pool.list(Count::from(1));
    pool.take(RowCount::from(0), Count::from(1), &mut recycled);
    assert_eq!(recycled.0[0].as_ptr(), allocation);
    pool.give(recycled);
}
