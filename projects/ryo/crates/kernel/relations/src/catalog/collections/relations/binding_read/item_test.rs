//! Independent distinct cells guard the public binding fact layout.
use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem as _;
use crate::catalog::types::BindingReadRow;
use crate::cells::types::{FileId, Integer, NodeId};
use crate::terms::types::Symbol;
use ryo_table::table::types::{ByteSpan, CellWord, Offset};

#[test]
fn distinct_identities_and_state_preserve_their_columns() {
    let expected = [
        CellWord::from(3_u64),
        CellWord::from(5_u64),
        CellWord::from(7_u64),
        CellWord::from(9_u64),
        CellWord::from(11_u64),
        CellWord::from(13_u64),
        CellWord::from(17_u64),
        CellWord::from(19_u64),
        CellWord::from(15_u64),
        CellWord::from(47_244_640_269_u64),
    ];
    let actual = <Declaration as RelationDeclaration>::Item::words(BindingReadRow {
        reference: NodeId::from(3_u64),
        name: Symbol::from(5_u32),
        scope: NodeId::from(7_u64),
        phase: NodeId::from(9_u64),
        context: Symbol::from(11_u32),
        state: Symbol::from(13_u32),
        since_major: Integer::from(17_i64),
        since_minor: Integer::from(19_i64),
        file: FileId::from(15_u32),
        span: ByteSpan {
            start: Offset::from(11_u32),
            end: Offset::from(13_u32),
        },
    });
    crate::cases::words(&actual, &expected);
}
