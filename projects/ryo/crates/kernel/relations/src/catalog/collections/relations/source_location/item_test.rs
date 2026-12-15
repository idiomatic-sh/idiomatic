//! Source-location row serialization keeps its coordinate columns distinct.

use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem as _;
use crate::catalog::types::SourceLocationRow;
use crate::cells::types::{FileId, Integer, NodeId};
use ryo_table::table::types::{ByteSpan, CellWord, Offset};

#[test]
fn coordinates_have_distinct_columns() {
    let expected = [
        CellWord::from(3_u64),
        CellWord::from(5_u64),
        CellWord::from(30_064_771_083_u64),
        CellWord::from(13_u64),
        CellWord::from(17_u64),
        CellWord::from(7_u64),
        CellWord::from(11_u64),
        CellWord::from(2_u64),
        CellWord::from(4_u64),
    ];
    let actual = <Declaration as RelationDeclaration>::Item::words(SourceLocationRow {
        id: NodeId::from(3_u64),
        file: FileId::from(5_u32),
        span: ByteSpan {
            start: Offset::from(7_u32),
            end: Offset::from(11_u32),
        },
        start_line: Integer::from(13_i64),
        end_line: Integer::from(17_i64),
        start_byte: Integer::from(7_i64),
        end_byte: Integer::from(11_i64),
        start_column: Integer::from(2_i64),
        end_column: Integer::from(4_i64),
    });
    crate::cases::words(&actual, &expected);
}
