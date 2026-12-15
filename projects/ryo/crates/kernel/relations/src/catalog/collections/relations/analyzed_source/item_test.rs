//! The `analyzed_source` relation's cases.

use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem as _;
use crate::catalog::types::AnalyzedSourceRow;
use crate::cells::types::FileId;
use ryo_table::table::types::CellWord;

fn row() -> AnalyzedSourceRow {
    AnalyzedSourceRow {
        path: FileId::from(3_u32),
    }
}

#[test]
fn a_row_is_1_numbers_in_column_order() {
    let expected = [CellWord::from(3_u64)];
    let actual = <Declaration as RelationDeclaration>::Item::words(row());
    crate::cases::words(&actual, &expected);
}
