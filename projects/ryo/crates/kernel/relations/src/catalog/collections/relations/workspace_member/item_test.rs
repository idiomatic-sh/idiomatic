//! The `workspace_member` relation's cases.

use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem as _;
use crate::catalog::types::WorkspaceMemberRow;
use crate::cells::types::FileId;
use ryo_table::table::types::CellWord;

fn row() -> WorkspaceMemberRow {
    WorkspaceMemberRow {
        workspace: FileId::from(3_u32),
        package: FileId::from(5_u32),
    }
}

#[test]
fn a_row_is_2_numbers_in_column_order() {
    let expected = [CellWord::from(3_u64), CellWord::from(5_u64)];
    let actual = <Declaration as RelationDeclaration>::Item::words(row());
    crate::cases::words(&actual, &expected);
}
