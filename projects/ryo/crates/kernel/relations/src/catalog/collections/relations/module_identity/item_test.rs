//! The real file identity and interned path occupy separate columns.
use super::item::Declaration;
use crate::catalog::schema::ModuleIdentityRow;
use crate::{cells::types::FileId, terms::types::Symbol};
use ryo_table::table::types::CellWord;

#[test]
fn row_words_preserve_column_order() {
    let expected = [
        CellWord::from(3_u64),
        CellWord::from(5_u64),
        CellWord::from(7_u64),
        CellWord::from(9_u64),
        CellWord::from(11_u64),
    ];
    let actual = crate::cells::service_test::encode::<Declaration>(ModuleIdentityRow {
        file: FileId::from(3_u32),
        path: Symbol::from(5_u32),
        module_name: Symbol::from(7_u32),
        package_name: Symbol::from(9_u32),
        package_root_name: Symbol::from(11_u32),
    });
    crate::cases::words(&actual, &expected);
}
