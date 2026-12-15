//! Distinct values guard the inherited identifier row layout.
use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem as _;
use crate::catalog::types::IdentifierRow;
use crate::{
    cells::types::{FileId, NodeId},
    terms::types::Symbol,
};
use ryo_table::table::types::{ByteSpan, CellWord, Offset};

#[test]
fn canonical_identifier_keeps_original_byte_span() {
    let expected = [
        CellWord::from(3_u64),
        CellWord::from(5_u64),
        CellWord::from(7_u64),
        CellWord::from(47_244_640_269_u64),
    ];
    let actual = <Declaration as RelationDeclaration>::Item::words(IdentifierRow {
        id: NodeId::from(3_u64),
        name: Symbol::from(5_u32),
        file: FileId::from(7_u32),
        span: ByteSpan {
            start: Offset::from(11_u32),
            end: Offset::from(13_u32),
        },
    });
    crate::cases::words(&actual, &expected);
}
