//! Typed item contract for pattern elements.
use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem as _;
use crate::catalog::types::PatternSyntaxRow;
use crate::cells::types::{FileId, Integer, NodeId};
use crate::terms::types::Symbol;
use ryo_table::table::types::{ByteSpan, CellWord, Offset};

#[test]
fn pattern_syntax_preserves_typed_columns() {
    let expected = [
        CellWord::from(1_u64),
        CellWord::from(2_u64),
        CellWord::from(3_u64),
        CellWord::from(4_u64),
        CellWord::from(128_077_u64),
        CellWord::from(6_u64),
        CellWord::from((0x7_u64 << 32_u32) | 0x8),
    ];
    let actual = <Declaration as RelationDeclaration>::Item::words(PatternSyntaxRow {
        id: NodeId::from(1_u64),
        carrier: NodeId::from(2_u64),
        kind: Symbol::from(3_u32),
        text: Symbol::from(4_u32),
        value: Integer::from(128_077_i64),
        file: FileId::from(6_u32),
        span: ByteSpan {
            start: Offset::from(7_u32),
            end: Offset::from(8_u32),
        },
    });
    crate::cases::words(&actual, &expected);
}
