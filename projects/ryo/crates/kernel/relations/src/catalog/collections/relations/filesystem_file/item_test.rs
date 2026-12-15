//! The `filesystem_file` relation's cases.

use super::item::Declaration;
use crate::catalog::schema::FilesystemFileRow;
use crate::cells::types::FileId;
use ryo_table::table::types::CellWord;

fn row() -> FilesystemFileRow {
    FilesystemFileRow {
        path: FileId::from(3_u32),
    }
}

#[test]
fn a_row_is_1_numbers_in_column_order() {
    let expected = [CellWord::from(3_u64)];
    let actual = crate::cells::service_test::encode::<Declaration>(row());
    crate::cases::words(&actual, &expected);
}
