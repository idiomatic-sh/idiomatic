//! The `defines` relation's cases.

use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem as _;
use crate::catalog::types::DefinesRow;
use crate::cells::types::{FileId, NodeId};
use crate::terms::types::DeclarationKind;
use crate::terms::types::Symbol;
use ryo_table::table::types::{ByteSpan, CellWord, Offset};

fn row() -> DefinesRow {
    DefinesRow {
        id: NodeId::from(3_u64),
        kind: DeclarationKind::Struct,
        refinement: Symbol::from(7_u32),
        name: Symbol::from(11_u32),
        owner: NodeId::from(13_u64),
        file: FileId::from(17_u32),
        span: ByteSpan {
            start: Offset::from(19_u32),
            end: Offset::from(23_u32),
        },
    }
}

#[test]
fn a_row_is_7_numbers_in_column_order() {
    let expected = [
        CellWord::from(3_u64),
        CellWord::from(4_294_901_763_u64),
        CellWord::from(7_u64),
        CellWord::from(11_u64),
        CellWord::from(13_u64),
        CellWord::from(17_u64),
        CellWord::from(81_604_378_647_u64),
    ];
    let actual = <Declaration as RelationDeclaration>::Item::words(row());
    crate::cases::words(&actual, &expected);
}
