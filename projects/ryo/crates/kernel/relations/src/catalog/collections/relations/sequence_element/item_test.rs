//! The `sequence_element` relation's cases.

use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem as _;
use crate::catalog::types::SequenceElementRow;
use crate::cells::types::{FileId, Flag, Integer, NodeId};
use crate::terms::types::Symbol;
use crate::terms::types::ValueKind;
use ryo_table::table::types::{ByteSpan, CellWord, Offset};

fn row() -> SequenceElementRow {
    SequenceElementRow {
        decoded: Symbol::from(3_u32),
        kind: ValueKind::Boolean,
        occurrence: NodeId::from(7_u64),
        ordinal: Integer::from(11_i64),
        owner: NodeId::from(13_u64),
        file: FileId::from(17_u32),
        span: ByteSpan {
            start: Offset::from(19_u32),
            end: Offset::from(23_u32),
        },
        text: Symbol::from(23_u32),
        boolean: Flag::Raised,
        integer: Integer::from(-31_i64),
        float: Symbol::from(37_u32),
        datetime: Symbol::from(41_u32),
        radix: Integer::from(16_i64),
    }
}

#[test]
fn a_row_is_13_numbers_in_column_order() {
    let expected = [
        CellWord::from(3_u64),
        CellWord::from(4_294_902_275_u64),
        CellWord::from(7_u64),
        CellWord::from(11_u64),
        CellWord::from(13_u64),
        CellWord::from(17_u64),
        CellWord::from(81_604_378_647_u64),
        CellWord::from(23_u64),
        CellWord::from(1_u64),
        CellWord::from(18_446_744_073_709_551_585_u64),
        CellWord::from(37_u64),
        CellWord::from(41_u64),
        CellWord::from(16_u64),
    ];
    let actual = <Declaration as RelationDeclaration>::Item::words(row());
    crate::cases::words(&actual, &expected);
}
