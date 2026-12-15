//! The `comment` relation's cases.

use super::item::Declaration;
use crate::catalog::schema::CommentRow;
use crate::cells::types::{FileId, Flag, NodeId};
use crate::terms::types::Symbol;
use ryo_table::table::types::{ByteSpan, CellWord, Offset};

fn row() -> CommentRow {
    CommentRow {
        id: NodeId::from(3_u64),
        text: Symbol::from(5_u32),
        file: FileId::from(7_u32),
        span: ByteSpan {
            start: Offset::from(11_u32),
            end: Offset::from(15_u32),
        },
        doc: Flag::Raised,
    }
}

#[test]
fn a_row_is_5_numbers_in_column_order() {
    let expected = [
        CellWord::from(3_u64),
        CellWord::from(5_u64),
        CellWord::from(7_u64),
        CellWord::from(47_244_640_271_u64),
        CellWord::from(1_u64),
    ];
    let actual = crate::cells::service_test::encode::<Declaration>(row());
    crate::cases::words(&actual, &expected);
}
