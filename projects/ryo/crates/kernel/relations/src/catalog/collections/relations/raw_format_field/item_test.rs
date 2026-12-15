//! Global order and local conversion identity remain separate typed columns.
use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem as _;
use crate::catalog::types::RawFormatFieldRow;
use crate::cells::types::{FileId, Integer, NodeId};
use crate::terms::types::Symbol;
use ryo_table::table::types::{ByteSpan, CellWord, Offset};

#[test]
fn raw_field_preserves_both_ordinals() {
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
        CellWord::from(10_u64),
        CellWord::from(11_u64),
        CellWord::from((0xc_u64 << 32_u32) | 0xd),
        CellWord::from(14_u64),
    ];
    let actual = <Declaration as RelationDeclaration>::Item::words(RawFormatFieldRow {
        id: NodeId::from(1_u64),
        segment: NodeId::from(2_u64),
        segment_ordinal: Integer::from(3_i64),
        ordinal: Integer::from(4_i64),
        segment_field_ordinal: Integer::from(5_i64),
        argument_kind: Symbol::from(6_u32),
        mapping_key: Symbol::from(7_u32),
        conversion: Symbol::from(8_u32),
        width_mode: Symbol::from(9_u32),
        precision_mode: Symbol::from(10_u32),
        file: FileId::from(11_u32),
        flags: Symbol::from(14_u32),
        span: ByteSpan {
            start: Offset::from(12_u32),
            end: Offset::from(13_u32),
        },
    });
    crate::cases::words(&actual, &expected);
}
