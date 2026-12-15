//! Independent distinct cells guard the public binding fact layout.
use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem as _;
use crate::catalog::types::BindingShadowRow;
use crate::cells::types::{FileId, NodeId};
use crate::terms::types::Symbol;
use ryo_table::table::types::CellWord;

#[test]
fn distinct_identities_and_state_preserve_their_columns() {
    let expected = [
        CellWord::from(3_u64),
        CellWord::from(5_u64),
        CellWord::from(7_u64),
        CellWord::from(9_u64),
        CellWord::from(11_u64),
        CellWord::from(13_u64),
        CellWord::from(15_u64),
    ];
    let actual = <Declaration as RelationDeclaration>::Item::words(BindingShadowRow {
        binding: NodeId::from(3_u64),
        previous: NodeId::from(5_u64),
        scope: NodeId::from(7_u64),
        previous_scope: NodeId::from(9_u64),
        phase: NodeId::from(11_u64),
        relationship: Symbol::from(13_u32),
        file: FileId::from(15_u32),
    });
    crate::cases::words(&actual, &expected);
}
