//! The `decorates` relation's cases.

use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem as _;
use crate::catalog::types::DecoratesRow;
use crate::cells::types::{FileId, Integer, NodeId};
use crate::terms::types::Symbol;
use ryo_table::table::types::{ByteSpan, CellWord, Offset};

fn row() -> DecoratesRow {
    DecoratesRow {
        occurrence: NodeId::from(3_u64),
        declaration: NodeId::from(5_u64),
        ordinal: Integer::from(7_i64),
        target: Symbol::from(11_u32),
        arguments: Symbol::from(12_u32),
        file: FileId::from(13_u32),
        span: ByteSpan {
            start: Offset::from(17_u32),
            end: Offset::from(21_u32),
        },
    }
}

#[test]
fn a_row_is_7_numbers_in_column_order() {
    let expected = [
        CellWord::from(3_u64),
        CellWord::from(5_u64),
        CellWord::from(7_u64),
        CellWord::from(11_u64),
        CellWord::from(12_u64),
        CellWord::from(13_u64),
        CellWord::from(73_014_444_053_u64),
    ];
    let actual = <Declaration as RelationDeclaration>::Item::words(row());
    crate::cases::words(&actual, &expected);
}
