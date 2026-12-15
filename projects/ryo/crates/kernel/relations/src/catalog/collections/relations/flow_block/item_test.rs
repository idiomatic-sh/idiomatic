//! Typed item contract for `flow-block`.
use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem as _;
use crate::catalog::types::FlowBlockRow;

use crate::cells::types::{FileId, Flag, Integer};
use ryo_table::table::types::CellWord;

#[test]
fn flow_block_preserves_typed_columns() {
    let expected = [
        CellWord::from(1_u64),
        CellWord::from(1_u64),
        CellWord::from(1_u64),
        CellWord::from(1_u64),
        CellWord::from(5_u64),
    ];
    let actual = <Declaration as RelationDeclaration>::Item::words(FlowBlockRow {
        block: Integer::from(1_i64),
        reachable: Flag::Raised,
        live: Flag::Raised,
        implicit_return: Flag::Raised,
        file: FileId::from(5_u32),
    });
    crate::cases::words(&actual, &expected);
}
