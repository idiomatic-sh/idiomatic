//! The `parameter` relation's cases.

use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem as _;
use crate::catalog::types::ParameterRow;
use crate::cells::types::{FileId, Integer, NodeId};
use crate::terms::types::ParameterKind;
use crate::terms::types::Symbol;
use ryo_table::table::types::{ByteSpan, CellWord, Offset};

fn row() -> ParameterRow {
    ParameterRow {
        id: NodeId::from(3_u64),
        kind: ParameterKind::PositionalOrKeyword,
        refinement: Symbol::from(7_u32),
        name: Symbol::from(11_u32),
        ordinal: Integer::from(13_i64),
        owner: NodeId::from(17_u64),
        file: FileId::from(19_u32),
        span: ByteSpan {
            start: Offset::from(23_u32),
            end: Offset::from(27_u32),
        },
    }
}

#[test]
fn a_row_is_8_numbers_in_column_order() {
    let expected = [
        CellWord::from(3_u64),
        CellWord::from(4_294_902_018_u64),
        CellWord::from(7_u64),
        CellWord::from(11_u64),
        CellWord::from(13_u64),
        CellWord::from(17_u64),
        CellWord::from(19_u64),
        CellWord::from(98_784_247_835_u64),
    ];
    let actual = <Declaration as RelationDeclaration>::Item::words(row());
    crate::cases::words(&actual, &expected);
}
