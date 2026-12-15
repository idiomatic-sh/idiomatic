//! Unit tests for `ColumnReader` type constructors and accessors.

use super::service::ColumnReader;
use super::types::{ColumnCursor, ReadAsks};

#[test]
fn worker_column_round_trips_empty_cursor() {
    let wrapped = ColumnReader::from(ColumnCursor::Empty);
    assert!(matches!(wrapped.0, ColumnCursor::Empty));
    assert_eq!(ReadAsks::default(), ReadAsks(0));
}
