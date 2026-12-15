//! The `syntax_error` relation's cases.

use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem as _;
use crate::catalog::types::SyntaxErrorRow;
use crate::cells::types::{FileId, NodeId};
use crate::terms::types::Symbol;
use ryo_table::table::types::{ByteSpan, CellWord, Offset};

fn row() -> SyntaxErrorRow {
    SyntaxErrorRow {
        id: NodeId::from(3_u64),
        message: Symbol::from(5_u32),
        phase: Symbol::from(8_u32),
        impact: Symbol::from(9_u32),
        code: Symbol::from(10_u32),
        file: FileId::from(7_u32),
        span: ByteSpan {
            start: Offset::from(11_u32),
            end: Offset::from(15_u32),
        },
    }
}

#[test]
fn a_row_is_7_numbers_in_column_order() {
    let expected = [
        CellWord::from(3_u64),
        CellWord::from(5_u64),
        CellWord::from(8_u64),
        CellWord::from(9_u64),
        CellWord::from(10_u64),
        CellWord::from(7_u64),
        CellWord::from(47_244_640_271_u64),
    ];
    let actual = <Declaration as RelationDeclaration>::Item::words(row());
    crate::cases::words(&actual, &expected);
}
