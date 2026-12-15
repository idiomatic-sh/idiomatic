//! Links use existing token IDs and one ordinary typed relation row.
use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem as _;
use crate::catalog::types::TokenLinkRow;
use crate::cells::types::{FileId, NodeId};
use crate::terms::types::Symbol;
use ryo_table::table::types::{ByteSpan, CellWord, Offset};

#[test]
fn token_edges_preserve_ids_and_source_token_span() {
    let expected = [
        CellWord::from(3_u64),
        CellWord::from(9_u64),
        CellWord::from(17_u64),
        CellWord::from(7_u64),
        CellWord::from(47_244_640_269_u64),
    ];
    let actual = <Declaration as RelationDeclaration>::Item::words(TokenLinkRow {
        source: NodeId::from(3_u64),
        target: NodeId::from(9_u64),
        link_kind: Symbol::from(17_u32),
        file: FileId::from(7_u32),
        span: ByteSpan {
            start: Offset::from(11_u32),
            end: Offset::from(13_u32),
        },
    });
    crate::cases::words(&actual, &expected);
}
