//! Independent distinct values guard the catalog layout without invented source positions.
use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem as _;
use crate::catalog::types::ImplicitSymbolRow;
use crate::cells::types::{FileId, Integer, NodeId};
use crate::terms::types::Symbol;
use ryo_table::table::types::CellWord;

#[test]
fn catalog_name_version_and_file_occupy_distinct_cells() {
    let expected = [
        CellWord::from(5_u64),
        CellWord::from(7_u64),
        CellWord::from(13_u64),
        CellWord::from(3_u64),
        CellWord::from(11_u64),
        CellWord::from(17_u64),
    ];
    let actual = <Declaration as RelationDeclaration>::Item::words(ImplicitSymbolRow {
        name: Symbol::from(5_u32),
        kind: Symbol::from(7_u32),
        scope: NodeId::from(13_u64),
        since_major: Integer::from(3_i64),
        since_minor: Integer::from(11_i64),
        file: FileId::from(17_u32),
    });
    crate::cases::words(&actual, &expected);
}
