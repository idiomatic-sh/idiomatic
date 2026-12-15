//! The `package_dependency` relation's cases.

use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem as _;
use crate::catalog::types::PackageDependencyRow;
use crate::terms::types::DependencyKind;
use crate::terms::types::DependencyOrigin;
use crate::terms::types::Symbol;
use crate::{
    cells::types::{FileId, Flag},
    terms::types::Optionality,
};
use ryo_table::table::types::CellWord;

fn row() -> PackageDependencyRow {
    PackageDependencyRow {
        source: FileId::from(3_u32),
        target: FileId::from(5_u32),
        binding: Symbol::from(7_u32),
        package: Symbol::from(11_u32),
        kind: DependencyKind::Build,
        condition: Symbol::from(17_u32),
        optional: Optionality::Optional,
        origin: DependencyOrigin::Git,
        requirement: Symbol::from(19_u32),
        exact: Flag::Raised,
        branch: Symbol::from(23_u32),
        tag: Symbol::from(29_u32),
        revision: Symbol::from(31_u32),
        interpreter: Symbol::from(37_u32),
        catalog: Symbol::from(41_u32),
        replacement: Symbol::from(43_u32),
    }
}

#[test]
fn a_row_is_16_numbers_in_column_order() {
    let expected = [
        CellWord::from(3_u64),
        CellWord::from(5_u64),
        CellWord::from(7_u64),
        CellWord::from(11_u64),
        CellWord::from(4_294_902_786_u64),
        CellWord::from(17_u64),
        CellWord::from(1_u64),
        CellWord::from(4_294_903_298_u64),
        CellWord::from(19_u64),
        CellWord::from(1_u64),
        CellWord::from(23_u64),
        CellWord::from(29_u64),
        CellWord::from(31_u64),
        CellWord::from(37_u64),
        CellWord::from(41_u64),
        CellWord::from(43_u64),
    ];
    let actual = <Declaration as RelationDeclaration>::Item::words(row());
    crate::cases::words(&actual, &expected);
}

#[test]
fn required_dependency_changes_only_the_optional_flag() {
    let mut expected = <Declaration as RelationDeclaration>::Item::words(row());
    assert_eq!(expected[6], CellWord::from(1_u64));
    expected[6] = CellWord::from(0_u64);
    let required = PackageDependencyRow {
        optional: Optionality::Required,
        ..row()
    };
    crate::cases::words(
        &<Declaration as RelationDeclaration>::Item::words(required),
        &expected,
    );
}
