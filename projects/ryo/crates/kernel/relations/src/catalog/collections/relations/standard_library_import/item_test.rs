//! Typed storage for one real import membership row.
use super::item::Declaration;
use crate::catalog::schema::StandardLibraryImportRow;
use crate::cells::types::{FileId, NodeId};
use crate::terms::types::Symbol;
use ryo_table::table::types::CellWord;

#[test]
fn an_import_membership_keeps_its_occurrence_target_and_file() {
    let expected = [
        CellWord::from(3_u64),
        CellWord::from(5_u64),
        CellWord::from(7_u64),
    ];
    let actual = crate::cells::service_test::encode::<Declaration>(StandardLibraryImportRow {
        occurrence: NodeId::from(3_u64),
        target: Symbol::from(5_u32),
        file: FileId::from(7_u32),
    });
    crate::cases::words(&actual, &expected);
}
