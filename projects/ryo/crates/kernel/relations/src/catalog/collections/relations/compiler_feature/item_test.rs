//! False is an explicit typed flag, distinct from an absent relation capability.
use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem as _;
use crate::catalog::types::CompilerFeatureRow;
use crate::cells::types::{FileId, Flag};
use crate::terms::types::Symbol;
use ryo_table::table::types::CellWord;

#[test]
fn a_raised_feature_flag_is_one_beside_its_file_and_feature() {
    let expected = [
        CellWord::from(7_u64),
        CellWord::from(19_u64),
        CellWord::from(1_u64),
    ];
    let actual = <Declaration as RelationDeclaration>::Item::words(CompilerFeatureRow {
        file: FileId::from(7_u32),
        feature: Symbol::from(19_u32),
        enabled: Flag::Raised,
    });
    crate::cases::words(&actual, &expected);
}

#[test]
fn a_lowered_feature_flag_is_zero_beside_its_file_and_feature() {
    let expected = [
        CellWord::from(7_u64),
        CellWord::from(19_u64),
        CellWord::from(0_u64),
    ];
    let actual = <Declaration as RelationDeclaration>::Item::words(CompilerFeatureRow {
        file: FileId::from(7_u32),
        feature: Symbol::from(19_u32),
        enabled: Flag::Lowered,
    });
    crate::cases::words(&actual, &expected);
}
