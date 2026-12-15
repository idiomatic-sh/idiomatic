//! Independent distinct cells guard the public resolution fact layout.
use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem as _;
use crate::catalog::types::BindingResolutionRow;
use crate::cells::types::{FileId, Integer, NodeId};
use crate::terms::types::Symbol;
use ryo_table::table::types::{ByteSpan, CellWord, Offset};

#[test]
fn distinct_identities_and_depths_preserve_their_columns() {
    let expected = [
        CellWord::from(3_u64),
        CellWord::from(5_u64),
        CellWord::from(7_u64),
        CellWord::from(9_u64),
        CellWord::from(11_u64),
        CellWord::from(13_u64),
        CellWord::from(15_u64),
        CellWord::from(17_u64),
        CellWord::from(19_u64),
        CellWord::from(90_194_313_239_u64),
    ];
    let actual = <Declaration as RelationDeclaration>::Item::words(BindingResolutionRow {
        reference: NodeId::from(3_u64),
        event: NodeId::from(5_u64),
        kind: Symbol::from(7_u32),
        scope: NodeId::from(9_u64),
        lexical: NodeId::from(11_u64),
        depth: Integer::from(13_i64),
        ordinal: Integer::from(15_i64),
        context: Symbol::from(17_u32),
        file: FileId::from(19_u32),
        span: ByteSpan {
            start: Offset::from(21_u32),
            end: Offset::from(23_u32),
        },
    });
    crate::cases::words(&actual, &expected);
}
