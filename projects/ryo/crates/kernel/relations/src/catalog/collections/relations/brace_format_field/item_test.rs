//! Typed item contract for brace-format fields.
use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem as _;
use crate::catalog::types::BraceFormatFieldRow;
use crate::cells::types::{FileId, Flag, Integer, NodeId};
use crate::terms::types::Symbol;
use ryo_table::table::types::{ByteSpan, CellWord, Offset};

#[test]
fn brace_format_field_preserves_typed_columns() {
    let expected = [
        CellWord::from(1_u64),
        CellWord::from(2_u64),
        CellWord::from(3_u64),
        CellWord::from(4_u64),
        CellWord::from(5_u64),
        CellWord::from(6_u64),
        CellWord::from(1_u64),
        CellWord::from(8_u64),
        CellWord::from(9_u64),
        CellWord::from((0xa_u64 << 32_u32) | 0xa),
    ];
    let actual = <Declaration as RelationDeclaration>::Item::words(BraceFormatFieldRow {
        id: NodeId::from(1_u64),
        ordinal: Integer::from(2_i64),
        context: Symbol::from(3_u32),
        parent_ordinal: Integer::from(4_i64),
        selector_kind: Symbol::from(5_u32),
        selector_index: Integer::from(6_i64),
        index_overflow: Flag::Raised,
        selector_name: Symbol::from(8_u32),
        file: FileId::from(9_u32),
        span: ByteSpan {
            start: Offset::from(10_u32),
            end: Offset::from(10_u32),
        },
    });
    crate::cases::words(&actual, &expected);
}
