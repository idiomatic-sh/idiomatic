//! Typed failure rows preserve the primary identity, derived detail and real file origin.
use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem as _;
use crate::catalog::types::FilesystemReadFailureRow;
use crate::cells::types::FileId;
use crate::terms::types::Symbol;
use ryo_table::table::types::{ByteSpan, CellWord, Offset};

#[test]
fn the_primary_file_detail_and_origin_have_distinct_columns() {
    let expected = [
        CellWord::from(3_u64),
        CellWord::from(5_u64),
        CellWord::from(0_u64),
    ];
    let actual = <Declaration as RelationDeclaration>::Item::words(FilesystemReadFailureRow {
        path: FileId::from(3_u32),
        detail: Symbol::from(5_u32),
        span: ByteSpan {
            start: Offset::from(0_u32),
            end: Offset::from(0_u32),
        },
    });
    crate::cases::words(&actual, &expected);
}
