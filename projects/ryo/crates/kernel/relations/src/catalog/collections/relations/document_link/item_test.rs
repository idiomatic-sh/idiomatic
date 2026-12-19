//! The `document_link` relation's cases.

use super::item::Declaration;
use crate::catalog::schema::DocumentLinkRow;
use crate::{
    cells::types::{FileId, NodeId},
    terms::types::Symbol,
};
use ryo_table::table::types::{ByteSpan, CellWord, Offset};

fn row() -> DocumentLinkRow {
    DocumentLinkRow {
        id: NodeId::from(3_u64),
        owner: NodeId::from(2_u64),
        target: Symbol::from(5_u32),
        file: FileId::from(7_u32),
        span: ByteSpan {
            start: Offset::from(11_u32),
            end: Offset::from(15_u32),
        },
    }
}

#[test]
fn a_row_is_5_numbers_in_column_order() {
    let expected = [
        CellWord::from(3_u64),
        CellWord::from(2_u64),
        CellWord::from(5_u64),
        CellWord::from(7_u64),
        CellWord::from(47_244_640_271_u64),
    ];
    let actual = crate::cells::service_test::encode::<Declaration>(row());
    crate::cases::words(&actual, &expected);
}
