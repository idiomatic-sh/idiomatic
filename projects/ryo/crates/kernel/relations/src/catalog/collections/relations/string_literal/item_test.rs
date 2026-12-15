//! The `string_literal` relation's cases.

use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem as _;
use crate::catalog::types::StringLiteralRow;
use crate::cells::types::{FileId, Flag, NodeId};
use crate::terms::types::Symbol;
use ryo_table::table::types::{ByteSpan, CellWord, Offset};

fn row() -> StringLiteralRow {
    StringLiteralRow {
        occurrence: NodeId::from(3_u64),
        owner: NodeId::from(5_u64),
        value: Symbol::from(7_u32),
        file: FileId::from(11_u32),
        span: ByteSpan {
            start: Offset::from(13_u32),
            end: Offset::from(17_u32),
        },
        import: Flag::Raised,
    }
}

#[test]
fn a_row_is_6_numbers_in_column_order() {
    let expected = [
        CellWord::from(3_u64),
        CellWord::from(5_u64),
        CellWord::from(7_u64),
        CellWord::from(11_u64),
        CellWord::from(55_834_574_865_u64),
        CellWord::from(1_u64),
    ];
    let actual = <Declaration as RelationDeclaration>::Item::words(row());
    crate::cases::words(&actual, &expected);
}
