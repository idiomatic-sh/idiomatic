//! Distinct values prove the shared row layout, including ordered version components.
use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem as _;
use crate::catalog::types::QualifiedNameRow;
use crate::{
    cells::types::{FileId, Integer, NodeId},
    terms::types::Symbol,
};
use ryo_table::table::types::{ByteSpan, CellWord, Offset};

#[test]
fn canonical_name_row_preserves_provenance_and_numeric_version_components() {
    let expected = [
        CellWord::from(3_u64),
        CellWord::from(5_u64),
        CellWord::from(7_u64),
        CellWord::from(3_u64),
        CellWord::from(11_u64),
        CellWord::from(17_u64),
        CellWord::from(47_244_640_269_u64),
    ];
    let actual = <Declaration as RelationDeclaration>::Item::words(QualifiedNameRow {
        id: NodeId::from(3_u64),
        path: Symbol::from(5_u32),
        provenance: Symbol::from(7_u32),
        since_major: Integer::from(3_i64),
        since_minor: Integer::from(11_i64),
        file: FileId::from(17_u32),
        span: ByteSpan {
            start: Offset::from(11_u32),
            end: Offset::from(13_u32),
        },
    });
    crate::cases::words(&actual, &expected);
}
