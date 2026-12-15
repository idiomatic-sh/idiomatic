//! Expression classifications preserve resolution and source identity.
use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem as _;
use crate::catalog::types::ExpressionTypeRow;
use crate::cells::types::{FileId, NodeId};
use ryo_table::table::types::{ByteSpan, CellWord, Offset};

#[test]
fn expression_type_row_retains_resolution_and_type() {
    let expected = [
        CellWord::from(3_u64),
        CellWord::from(17_u64),
        CellWord::from(23_u64),
        CellWord::from(7_u64),
        CellWord::from(47_244_640_269_u64),
    ];
    let actual = <Declaration as RelationDeclaration>::Item::words(ExpressionTypeRow {
        id: NodeId::from(3_u64),
        resolution: crate::terms::types::Symbol::from(17_u32),
        type_: crate::terms::types::Symbol::from(23_u32),
        file: FileId::from(7_u32),
        span: ByteSpan {
            start: Offset::from(11_u32),
            end: Offset::from(13_u32),
        },
    });
    crate::cases::words(&actual, &expected);
}
