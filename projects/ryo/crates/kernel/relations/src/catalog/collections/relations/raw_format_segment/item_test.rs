//! Raw segment identity and malformed-state columns survive typed row encoding.
use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem as _;
use crate::catalog::types::RawFormatSegmentRow;
use crate::cells::types::{FileId, Flag, Integer, NodeId};
use crate::terms::types::Symbol;
use ryo_table::table::types::{ByteSpan, CellWord, Offset};

#[test]
fn raw_segment_preserves_identity_and_outcome() {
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
        CellWord::from(1_u64),
        CellWord::from(0_u64),
        CellWord::from(1_u64),
        CellWord::from(13_u64),
        CellWord::from((0xe_u64 << 32_u32) | 0xf),
    ];
    let actual = <Declaration as RelationDeclaration>::Item::words(RawFormatSegmentRow {
        id: NodeId::from(1_u64),
        segment: NodeId::from(2_u64),
        segment_ordinal: Integer::from(3_i64),
        dialect: Symbol::from(4_u32),
        outcome: Symbol::from(5_u32),
        error_category: Symbol::from(6_u32),
        error_character: Symbol::from(7_u32),
        error_index: Integer::from(8_i64),
        positional_consumption: Integer::from(9_i64),
        mapping_present: Flag::Raised,
        dynamic_width: Flag::Lowered,
        dynamic_precision: Flag::Raised,
        file: FileId::from(13_u32),
        span: ByteSpan {
            start: Offset::from(14_u32),
            end: Offset::from(15_u32),
        },
    });
    crate::cases::words(&actual, &expected);
}
