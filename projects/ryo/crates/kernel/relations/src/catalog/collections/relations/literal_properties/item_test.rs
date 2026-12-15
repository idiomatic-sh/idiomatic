//! The row keeps three independent predicates and the original source identity.
use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem as _;
use crate::catalog::types::LiteralPropertiesRow;
use crate::cells::types::{FileId, Flag, NodeId};
use crate::terms::types::Symbol;
use ryo_table::table::types::{ByteSpan, CellWord, Offset};

#[test]
fn literal_property_flags_stay_independent_of_the_literal_category() {
    let expected = [
        CellWord::from(3_u64),
        CellWord::from(17_u64),
        CellWord::from(1_u64),
        CellWord::from(0_u64),
        CellWord::from(0_u64),
        CellWord::from(7_u64),
        CellWord::from(47_244_640_269_u64),
    ];
    let actual = <Declaration as RelationDeclaration>::Item::words(LiteralPropertiesRow {
        id: NodeId::from(3_u64),
        kind: Symbol::from(17_u32),
        zero: Flag::Raised,
        empty: Flag::Lowered,
        boolean: Flag::Lowered,
        file: FileId::from(7_u32),
        span: ByteSpan {
            start: Offset::from(11_u32),
            end: Offset::from(13_u32),
        },
    });
    crate::cases::words(&actual, &expected);
}
