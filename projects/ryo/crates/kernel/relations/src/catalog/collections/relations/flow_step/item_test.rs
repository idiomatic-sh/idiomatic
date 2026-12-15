//! Typed item contract for `flow-step`.
use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem as _;
use crate::catalog::types::FlowStepRow;

use crate::cells::types::{FileId, Integer, NodeId};
use crate::terms::types::Symbol;
use ryo_table::table::types::CellWord;

#[test]
fn flow_step_preserves_typed_columns() {
    let expected = [
        CellWord::from(1_u64),
        CellWord::from(2_u64),
        CellWord::from(3_u64),
        CellWord::from(4_u64),
        CellWord::from(5_u64),
    ];
    let actual = <Declaration as RelationDeclaration>::Item::words(FlowStepRow {
        block: Integer::from(1_i64),
        ordinal: Integer::from(2_i64),
        step_kind: Symbol::from(3_u32),
        node: NodeId::from(4_u64),
        file: FileId::from(5_u32),
    });
    crate::cases::words(&actual, &expected);
}
