//! Independent distinct cells guard the public lookup-path fact layout.
use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem as _;
use crate::catalog::types::LookupScopeRow;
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
        CellWord::from(64_424_509_457_u64),
    ];
    let actual = <Declaration as RelationDeclaration>::Item::words(LookupScopeRow {
        reference: NodeId::from(3_u64),
        name: Symbol::from(5_u32),
        scope: NodeId::from(7_u64),
        depth: Integer::from(9_i64),
        context: Symbol::from(11_u32),
        file: FileId::from(13_u32),
        span: ByteSpan {
            start: Offset::from(15_u32),
            end: Offset::from(17_u32),
        },
    });
    crate::cases::words(&actual, &expected);
}
