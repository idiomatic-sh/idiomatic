//! Unit tests for `WorkerColumn` type constructors and accessors.

use super::types::{ColumnCursor, ReadAsks, WorkerColumn};

#[test]
fn worker_column_round_trips_empty_cursor() {
    let wrapped = WorkerColumn::from_cursor(ColumnCursor::Empty);
    assert!(matches!(wrapped.cursor(), ColumnCursor::Empty));
    assert_eq!(ReadAsks::default(), ReadAsks(0));
}
