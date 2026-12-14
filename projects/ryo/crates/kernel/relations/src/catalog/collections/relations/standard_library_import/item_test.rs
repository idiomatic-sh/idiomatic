//! Typed storage for one real import membership row.
use crate::catalog::interface::RelationsItem as _;
use crate::catalog::types::{StandardLibraryImport, StandardLibraryImportRow};
use crate::cells::types::{FileId, NodeId};
use crate::terms::types::Symbol;
use ryo_table::CellWord;

#[test]
fn an_import_membership_keeps_its_occurrence_target_and_file() {
    let expected = [
        CellWord::from(3_u64),
        CellWord::from(5_u64),
        CellWord::from(7_u64),
    ];
    let actual = StandardLibraryImport::words(StandardLibraryImportRow {
        occurrence: NodeId::from(3_u64),
        target: Symbol::from(5_u32),
        file: FileId::from(7_u32),
    });
    crate::cases::words(&actual, &expected);
}
