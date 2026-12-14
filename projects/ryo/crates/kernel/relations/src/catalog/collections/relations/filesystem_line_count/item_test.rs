//! The `filesystem_line_count` relation's cases.

use crate::catalog::interface::RelationsItem as _;
use crate::catalog::types::{FilesystemLineCount, FilesystemLineCountRow};
use crate::cells::types::{FileId, Integer};
use ryo_table::CellWord;

fn row() -> FilesystemLineCountRow {
    FilesystemLineCountRow {
        path: FileId::from(3_u32),
        lines: Integer::from(5_i64),
    }
}

#[test]
fn a_row_is_2_numbers_in_column_order() {
    let expected = [CellWord::from(3_u64), CellWord::from(5_u64)];
    let actual = FilesystemLineCount::words(row());
    crate::cases::words(&actual, &expected);
}
