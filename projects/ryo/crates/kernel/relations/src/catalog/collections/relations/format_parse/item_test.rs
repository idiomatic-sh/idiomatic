//! The parser outcome, not the summary's zero values, distinguishes empty, malformed and dynamic inputs.
use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem as _;
use crate::catalog::types::FormatParseRow;
use crate::cells::types::{FileId, Flag, Integer, NodeId};
use crate::terms::types::Symbol;
use ryo_table::table::types::{ByteSpan, CellWord, Offset};

#[test]
fn format_parser_output_keeps_error_state_and_summary_columns_distinct() {
    let expected = [
        CellWord::from(1_u64),
        CellWord::from(2_u64),
        CellWord::from(3_u64),
        CellWord::from(4_u64),
        CellWord::from(5_u64),
        CellWord::from(6_u64),
        CellWord::from(7_u64),
        CellWord::from(8_u64),
        CellWord::from(1_u64),
        CellWord::from(0_u64),
        CellWord::from(1_u64),
        CellWord::from(12_u64),
        CellWord::from((0xd_u64 << 32_u32) | 0xd),
    ];
    let actual = <Declaration as RelationDeclaration>::Item::words(FormatParseRow {
        id: NodeId::from(1_u64),
        dialect: Symbol::from(2_u32),
        representation: Symbol::from(3_u32),
        outcome: Symbol::from(4_u32),
        error_category: Symbol::from(5_u32),
        error_character: Symbol::from(6_u32),
        error_index: Integer::from(7_i64),
        positional_consumption: Integer::from(8_i64),
        mapping_present: Flag::Raised,
        dynamic_width: Flag::Lowered,
        dynamic_precision: Flag::Raised,
        file: FileId::from(12_u32),
        span: ByteSpan {
            start: Offset::from(13_u32),
            end: Offset::from(13_u32),
        },
    });
    crate::cases::words(&actual, &expected);
}
