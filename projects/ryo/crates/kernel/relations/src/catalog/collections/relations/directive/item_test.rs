//! The `directive` relation's cases.

use super::item::Declaration;
use crate::catalog::schema::DirectiveRow;
use crate::cells::types::FileId;
use crate::terms::types::Symbol;
use ryo_table::table::types::{ByteSpan, CellWord, Offset};

fn row() -> DirectiveRow {
    DirectiveRow {
        file: FileId::from(7_u32),
        span: ByteSpan {
            start: Offset::from(11_u32),
            end: Offset::from(15_u32),
        },
        kind: Symbol::from(5_u32),
        text: Symbol::from(9_u32),
    }
}

#[test]
fn a_row_is_4_numbers_in_column_order() {
    let expected = [
        CellWord::from(7_u64),
        CellWord::from(47_244_640_271_u64),
        CellWord::from(5_u64),
        CellWord::from(9_u64),
    ];
    let actual = crate::cells::service_test::encode::<Declaration>(row());
    crate::cases::words(&actual, &expected);
}
