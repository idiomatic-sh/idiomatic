//! The twelve named columns preserve their declared order.
use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem as _;
use crate::catalog::types::FormatSpecificationRow;
use crate::cells::types::{FileId, Integer, NodeId};
use crate::terms::types::Symbol;
use ryo_table::table::types::{ByteSpan, CellWord, Offset};

#[test]
fn row_codec_preserves_field_ancestry_and_origin() {
    let expected = [
        CellWord::from(1_u64),
        CellWord::from(2_u64),
        CellWord::from(u64::MAX),
        CellWord::from(3_u64),
        CellWord::from(4_u64),
        CellWord::from(5_u64),
        CellWord::from(6_u64),
        CellWord::from(7_u64),
        CellWord::from(8_u64),
        CellWord::from(9_u64),
        CellWord::from(10_u64),
        CellWord::from(38_654_705_674_u64),
    ];
    let actual = <Declaration as RelationDeclaration>::Item::words(FormatSpecificationRow {
        id: NodeId::from(1_u64),
        ordinal: Integer::from(2_i64),
        parent_ordinal: Integer::from(-1_i64),
        origin: NodeId::from(3_u64),
        source_kind: Symbol::from(4_u32),
        value: Symbol::from(5_u32),
        outcome: Symbol::from(6_u32),
        invalid_type: Symbol::from(7_u32),
        selector: Symbol::from(8_u32),
        conversion: Symbol::from(9_u32),
        file: FileId::from(10_u32),
        span: ByteSpan {
            start: Offset::from(9_u32),
            end: Offset::from(10_u32),
        },
    });
    crate::cases::words(&actual, &expected);
}
