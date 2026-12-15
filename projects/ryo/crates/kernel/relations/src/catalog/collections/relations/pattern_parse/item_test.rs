//! Typed item contract for pattern parse outcomes.
use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem as _;
use crate::catalog::types::PatternParseRow;
use crate::cells::types::{FileId, NodeId};
use crate::terms::types::Symbol;
use ryo_table::table::types::{ByteSpan, CellWord, Offset};

#[test]
fn pattern_parse_preserves_typed_columns() {
    let expected = [
        CellWord::from(1_u64),
        CellWord::from(2_u64),
        CellWord::from(3_u64),
        CellWord::from(4_u64),
        CellWord::from(5_u64),
        CellWord::from((0x6_u64 << 32_u32) | 0x7),
    ];
    let actual = <Declaration as RelationDeclaration>::Item::words(PatternParseRow {
        carrier: NodeId::from(1_u64),
        flags: Symbol::from(2_u32),
        outcome: Symbol::from(3_u32),
        error: Symbol::from(4_u32),
        file: FileId::from(5_u32),
        span: ByteSpan {
            start: Offset::from(6_u32),
            end: Offset::from(7_u32),
        },
    });
    crate::cases::words(&actual, &expected);
}
