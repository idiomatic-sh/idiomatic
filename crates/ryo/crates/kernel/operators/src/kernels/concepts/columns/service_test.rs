//! Verify single-row table and cursor trait adapters.
use super::schema::Row;
use ryo_table::{CellKind, CellWord, ColumnRead as _, StoredRead as _, TableColumns as _};

#[test]
fn exposes_single_row_cells_and_column_cursors() {
    let row = Row {
        width: 2.into(),
        kind: |col| {
            if u32::from(col) == 0 {
                CellKind::Node
            } else {
                CellKind::Number
            }
        },
        value: |col| CellWord::from(u64::from(u32::from(col)) + 10),
    };
    assert_eq!(usize::from(row.width()), 2);
    assert_eq!(usize::from(row.rows()), 1);
    assert_eq!(row.kind(0.into()), CellKind::Node);
    assert_eq!(row.kind(1.into()), CellKind::Number);
    assert_eq!(u64::from(row.cell(0.into(), 0.into())), 10);
    assert_eq!(u64::from(row.column(1.into()).at(0.into())), 11);
}
