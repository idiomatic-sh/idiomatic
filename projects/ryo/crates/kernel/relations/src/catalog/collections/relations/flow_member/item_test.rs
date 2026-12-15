//! Typed item contract for `flow-member`.
use super::item::Declaration;
use crate::catalog::schema::FlowMemberRow;

use crate::cells::types::{FileId, Integer, NodeId};
use ryo_table::table::types::CellWord;

#[test]
fn flow_member_preserves_typed_columns() {
    let expected = [
        CellWord::from(1_u64),
        CellWord::from(2_u64),
        CellWord::from(3_u64),
    ];
    let actual = crate::cells::service_test::encode::<Declaration>(FlowMemberRow {
        node: NodeId::from(1_u64),
        block: Integer::from(2_i64),
        file: FileId::from(3_u32),
    });
    crate::cases::words(&actual, &expected);
}
