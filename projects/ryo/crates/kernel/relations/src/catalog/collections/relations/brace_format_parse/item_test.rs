//! Typed item contract for brace-format outcomes.
use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem as _;
use crate::catalog::types::BraceFormatParseRow;
use crate::cells::types::{FileId, Integer, NodeId};
use crate::terms::types::Symbol;
use ryo_table::table::types::{ByteSpan, CellWord, Offset};

#[test]
fn brace_format_parse_preserves_typed_columns() {
    let expected = [
        CellWord::from(1_u64),
        CellWord::from(2_u64),
        CellWord::from(3_u64),
        CellWord::from(4_u64),
        CellWord::from(5_u64),
        CellWord::from(6_u64),
        CellWord::from(7_u64),
        CellWord::from(8_u64),
        CellWord::from(9_u64),
        CellWord::from((0xa_u64 << 32_u32) | 0xa),
    ];
    let actual = <Declaration as RelationDeclaration>::Item::words(BraceFormatParseRow {
        id: NodeId::from(1_u64),
        representation: Symbol::from(2_u32),
        outcome: Symbol::from(3_u32),
        error_category: Symbol::from(4_u32),
        automatic_count: Integer::from(5_i64),
        indexed_count: Integer::from(6_i64),
        keyword_count: Integer::from(7_i64),
        nested_field_count: Integer::from(8_i64),
        file: FileId::from(9_u32),
        span: ByteSpan {
            start: Offset::from(10_u32),
            end: Offset::from(10_u32),
        },
    });
    crate::cases::words(&actual, &expected);
}
