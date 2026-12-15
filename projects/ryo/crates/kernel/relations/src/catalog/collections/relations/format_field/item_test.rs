//! The field shape distinguishes positional conversion selectors from decoded mapping keys.
use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem as _;
use crate::catalog::types::FormatFieldRow;
use crate::cells::types::{FileId, Integer, NodeId};
use crate::terms::types::Symbol;
use ryo_table::table::types::{ByteSpan, CellWord, Offset};

#[test]
fn format_field_retains_its_conversion_and_consumption_modes() {
    let expected = [
        CellWord::from(1_u64),
        CellWord::from(2_u64),
        CellWord::from(3_u64),
        CellWord::from(4_u64),
        CellWord::from(5_u64),
        CellWord::from(6_u64),
        CellWord::from(7_u64),
        CellWord::from(8_u64),
        CellWord::from((0x9_u64 << 32_u32) | 0x9),
    ];
    let actual = <Declaration as RelationDeclaration>::Item::words(FormatFieldRow {
        id: NodeId::from(1_u64),
        ordinal: Integer::from(2_i64),
        argument_kind: Symbol::from(3_u32),
        mapping_key: Symbol::from(4_u32),
        conversion: Symbol::from(5_u32),
        width_mode: Symbol::from(6_u32),
        precision_mode: Symbol::from(7_u32),
        file: FileId::from(8_u32),
        span: ByteSpan {
            start: Offset::from(9_u32),
            end: Offset::from(9_u32),
        },
    });
    crate::cases::words(&actual, &expected);
}
