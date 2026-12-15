//! Every embedded-expression column has an independently chosen value.
use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem as _;
use crate::catalog::types::EmbeddedExpressionRow;
use crate::cells::types::{FileId, NodeId};
use crate::terms::types::Symbol;
use ryo_table::table::types::{ByteSpan, CellWord, Offset};
/// No parser is needed to verify the row encoding.

#[test]
fn embedded_provenance_row_layout() {
    let expected = [
        CellWord::from(3_u64),
        CellWord::from(5_u64),
        CellWord::from(7_u64),
        CellWord::from(11_u64),
        CellWord::from(13_u64),
        CellWord::from(73_014_444_051_u64),
    ];
    let actual = <Declaration as RelationDeclaration>::Item::words(EmbeddedExpressionRow {
        root: NodeId::from(3_u64),
        host: NodeId::from(5_u64),
        context: Symbol::from(7_u32),
        mapping: Symbol::from(11_u32),
        file: FileId::from(13_u32),
        span: ByteSpan {
            start: Offset::from(17_u32),
            end: Offset::from(19_u32),
        },
    });
    crate::cases::words(&actual, &expected);
}
