//! A worker can copy a column cursor while it keeps its underlying cells borrowed.
use crate::{CellWord, ColumnRead, RowNumber};

#[derive(Clone, Copy)]
struct Cursor<'a>(&'a [CellWord]);

impl ColumnRead for Cursor<'_> {
    fn at(&self, row: RowNumber) -> CellWord {
        self.0[usize::try_from(u32::from(row)).expect("fixture ordinal")]
    }
}

#[test]
fn table_ports_compose_on_one_worker() {
    let cells = [57, 83].map(CellWord::from);
    let cursor = Cursor(&cells);
    let copy = cursor;
    assert_eq!(copy.at(1.into()), cells[1]);
    assert_eq!(cursor.at(0.into()), cells[0]);
}
