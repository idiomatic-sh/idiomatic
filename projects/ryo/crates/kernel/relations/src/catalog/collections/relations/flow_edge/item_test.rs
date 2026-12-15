//! Typed item contract for `flow-edge`.
use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem as _;
use crate::catalog::types::FlowEdgeRow;

use crate::cells::types::{FileId, Integer};
use crate::terms::types::Symbol;
use ryo_table::table::types::CellWord;

#[test]
fn flow_edge_preserves_typed_columns() {
    let expected = [
        CellWord::from(1_u64),
        CellWord::from(2_u64),
        CellWord::from(3_u64),
        CellWord::from(4_u64),
        CellWord::from(5_u64),
    ];
    let actual = <Declaration as RelationDeclaration>::Item::words(FlowEdgeRow {
        source: Integer::from(1_i64),
        target: Integer::from(2_i64),
        edge_kind: Symbol::from(3_u32),
        ordinal: Integer::from(4_i64),
        file: FileId::from(5_u32),
    });
    crate::cases::words(&actual, &expected);
}
