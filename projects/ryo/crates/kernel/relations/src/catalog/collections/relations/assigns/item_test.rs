//! The `assigns` relation's cases.

use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem as _;
use crate::catalog::types::AssignsRow;
use crate::cells::types::{FileId, NodeId};
use ryo_table::table::types::{ByteSpan, CellWord, Offset};

fn row() -> AssignsRow {
    AssignsRow {
        occurrence: NodeId::from(3_u64),
        binding: NodeId::from(5_u64),
        value: NodeId::from(7_u64),
        owner: NodeId::from(11_u64),
        file: FileId::from(13_u32),
        span: ByteSpan {
            start: Offset::from(17_u32),
            end: Offset::from(21_u32),
        },
    }
}

#[test]
fn a_row_is_6_numbers_in_column_order() {
    let expected = [
        CellWord::from(3_u64),
        CellWord::from(5_u64),
        CellWord::from(7_u64),
        CellWord::from(11_u64),
        CellWord::from(13_u64),
        CellWord::from(73_014_444_053_u64),
    ];
    let actual = <Declaration as RelationDeclaration>::Item::words(row());
    crate::cases::words(&actual, &expected);
}
