//! The typed row retains the configured version components.

use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem as _;
use crate::catalog::types::LanguageTargetRow;
use crate::cells::types::{FileId, Integer};
use ryo_table::table::types::CellWord;

#[test]
fn target_version_belongs_to_its_source_file() {
    let expected = [
        CellWord::from(7_u64),
        CellWord::from(3_u64),
        CellWord::from(11_u64),
    ];
    let actual = <Declaration as RelationDeclaration>::Item::words(LanguageTargetRow {
        file: FileId::from(7_u32),
        major: Integer::from(3_i64),
        minor: Integer::from(11_i64),
    });
    crate::cases::words(&actual, &expected);
}
