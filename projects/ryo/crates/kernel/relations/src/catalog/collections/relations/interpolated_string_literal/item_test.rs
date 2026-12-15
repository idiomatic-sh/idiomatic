//! Decoded fragments keep their owning string, text, file and source interval in typed columns.

use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem as _;
use crate::catalog::types::InterpolatedStringLiteralRow;
use crate::cells::types::{FileId, NodeId};
use crate::terms::types::Symbol;
use ryo_table::table::types::{ByteSpan, CellWord, Offset};

#[test]
fn a_fragment_keeps_its_owner_text_file_and_span() {
    let expected = [
        CellWord::from(3_u64),
        CellWord::from(5_u64),
        CellWord::from(7_u64),
        CellWord::from(11_u64),
        CellWord::from(55_834_574_861_u64),
    ];
    let actual = <Declaration as RelationDeclaration>::Item::words(InterpolatedStringLiteralRow {
        id: NodeId::from(3_u64),
        owner: NodeId::from(5_u64),
        value: Symbol::from(7_u32),
        file: FileId::from(11_u32),
        span: ByteSpan {
            start: Offset::from(13_u32),
            end: Offset::from(13_u32),
        },
    });
    crate::cases::words(&actual, &expected);
}
