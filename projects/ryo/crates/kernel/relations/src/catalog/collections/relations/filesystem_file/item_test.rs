//! The `filesystem_file` relation's cases.

use crate::catalog::interface::RelationsItem as _;
use crate::catalog::types::{FilesystemFile, FilesystemFileRow};
use crate::cells::types::FileId;
use ryo_table::CellWord;

fn row() -> FilesystemFileRow {
    FilesystemFileRow {
        path: FileId::from(3_u32),
    }
}

#[test]
fn a_row_is_1_numbers_in_column_order() {
    let expected = [CellWord::from(3_u64)];
    let actual = FilesystemFile::words(row());
    crate::cases::words(&actual, &expected);
}
