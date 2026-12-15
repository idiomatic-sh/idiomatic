//! A key points to an original occurrence in the same source file.

use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem as _;
use crate::catalog::types::ConstantKeyRow;
use crate::cells::types::{FileId, NodeId};
use ryo_table::table::types::{ByteSpan, Offset};

#[test]
fn constant_keys_retain_occurrence_and_representative_identities() {
    let expected =
        [2, 5, 3, (11_u64 << 32_u32) | 0x0011].map(ryo_table::table::types::CellWord::from);
    let actual = <Declaration as RelationDeclaration>::Item::words(ConstantKeyRow {
        id: NodeId::from(2_u64),
        key: NodeId::from(5_u64),
        file: FileId::from(3_u32),
        span: ByteSpan {
            start: Offset::from(11_u32),
            end: Offset::from(17_u32),
        },
    });
    crate::cases::words(&actual, &expected);
}
