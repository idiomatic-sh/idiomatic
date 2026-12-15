//! Five fixed words preserve IDs, symbols and the real source span.

use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem as _;
use crate::catalog::types::NumericLiteralRow;
use crate::cells::types::Value as CellValue;
use crate::cells::types::{FileId, Flag, NodeId};
use crate::terms::types::Symbol;
use ryo_table::table::types::{ByteSpan, CellWord, Offset};

const CELL_VALUE_BYTES: usize = 16;

#[test]
fn numeric_payload_is_a_symbol_without_widening_row_values() {
    let expected = (
        [
            CellWord::from(3_u64),
            CellWord::from(17_u64),
            CellWord::from(23_u64),
            CellWord::from(1_u64),
            CellWord::from(7_u64),
            CellWord::from(47_244_640_269_u64),
        ],
        CELL_VALUE_BYTES,
    );
    let actual = (
        <Declaration as RelationDeclaration>::Item::words(NumericLiteralRow {
            id: NodeId::from(3_u64),
            kind: Symbol::from(17_u32),
            value: Symbol::from(23_u32),
            exact_digits: Flag::Raised,
            file: FileId::from(7_u32),
            span: ByteSpan {
                start: Offset::from(11_u32),
                end: Offset::from(13_u32),
            },
        }),
        size_of::<CellValue>(),
    );
    crate::cases::words(&actual.0, &expected.0);
    assert_eq!(actual.1, expected.1);
}
