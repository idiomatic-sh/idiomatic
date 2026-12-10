//! The `semantic_child` relation's cases.

use super::super::interface::RelationsItem as _;
use super::item::{SemanticChild, SemanticChildRow};
use crate::Symbol;
use crate::{FileId, Integer, NodeId};
use ryo_table::CellWord;

fn row() -> SemanticChildRow {
    SemanticChildRow {
        parent: NodeId::from(3_u64),
        child: NodeId::from(5_u64),
        ordinal: Integer::from(7_i64),
        field: Symbol::from(11_u32),
        file: FileId::from(13_u32),
    }
}

#[test]
fn a_row_is_5_numbers_in_column_order() {
    let expected = [
        CellWord::from(3_u64),
        CellWord::from(5_u64),
        CellWord::from(7_u64),
        CellWord::from(11_u64),
        CellWord::from(13_u64),
    ];
    let actual = SemanticChild::words(row());
    crate::cases::words(&actual, &expected);
}
