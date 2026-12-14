//! Typed item contract for `flow-member`.
use super::item::Schema;
use crate::catalog::interface::RelationsItem as _;
use crate::catalog::types::FlowMemberRow;

use crate::cells::types::{FileId, Integer, NodeId};
use ryo_table::CellWord;

#[test]
fn flow_member_preserves_typed_columns() {
    let expected = [
        CellWord::from(1_u64),
        CellWord::from(2_u64),
        CellWord::from(3_u64),
    ];
    let actual = Schema::words(FlowMemberRow {
        node: NodeId::from(1_u64),
        block: Integer::from(2_i64),
        file: FileId::from(3_u32),
    });
    crate::cases::words(&actual, &expected);
}
