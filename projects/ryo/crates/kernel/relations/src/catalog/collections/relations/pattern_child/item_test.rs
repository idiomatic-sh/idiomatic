//! Typed item contract for pattern edges.
use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem as _;
use crate::catalog::types::PatternChildRow;
use crate::cells::types::{FileId, Integer, NodeId};
use crate::terms::types::Symbol;
use ryo_table::table::types::CellWord;

#[test]
fn pattern_child_preserves_typed_columns() {
    let expected = [
        CellWord::from(1_u64),
        CellWord::from(2_u64),
        CellWord::from(3_u64),
        CellWord::from(4_u64),
        CellWord::from(5_u64),
    ];
    let actual = <Declaration as RelationDeclaration>::Item::words(PatternChildRow {
        parent: NodeId::from(1_u64),
        child: NodeId::from(2_u64),
        ordinal: Integer::from(3_i64),
        field: Symbol::from(4_u32),
        file: FileId::from(5_u32),
    });
    crate::cases::words(&actual, &expected);
}
