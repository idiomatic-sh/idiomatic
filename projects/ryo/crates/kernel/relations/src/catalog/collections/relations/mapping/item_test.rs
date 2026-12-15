//! The `mapping` relation's cases.

use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem as _;
use crate::catalog::types::MappingRow;
use crate::cells::types::{FileId, Integer, NodeId};
use crate::terms::types::MappingKind;
use ryo_table::table::types::CellWord;

fn row() -> MappingRow {
    MappingRow {
        id: NodeId::from(3_u64),
        kind: MappingKind::Dotted,
        ordinal: Integer::from(7_i64),
        owner: NodeId::from(11_u64),
        file: FileId::from(13_u32),
    }
}

#[test]
fn a_row_is_5_numbers_in_column_order() {
    let expected = [
        CellWord::from(3_u64),
        CellWord::from(4_294_902_530_u64),
        CellWord::from(7_u64),
        CellWord::from(11_u64),
        CellWord::from(13_u64),
    ];
    let actual = <Declaration as RelationDeclaration>::Item::words(row());
    crate::cases::words(&actual, &expected);
}
