//! Public schema and typed row words of an engine-owned input fact.
use super::constants;
use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem as _;
use crate::catalog::types::{FilesystemExecutableColumn, FilesystemExecutableRow};
use crate::cells::types::{FileId, Flag};
use ryo_table::table::types::CellWord;

/// What the schema and the words of both flags answer.
#[derive(Debug, PartialEq, Eq)]
struct Observed {
    name: &'static str,
    path_column: &'static str,
    executable_column: &'static str,
}

#[test]
fn schema_and_rows_preserve_file_then_boolean_without_an_unknown_sentinel() {
    let expected = Observed {
        name: "filesystem.executable",
        path_column: "path",
        executable_column: "executable",
    };
    let actual = Observed {
        name: constants::NAME.into(),
        path_column: constants::column_name(FilesystemExecutableColumn::Path).into(),
        executable_column: constants::column_name(FilesystemExecutableColumn::Executable).into(),
    };
    for (executable, bit) in [(Flag::Lowered, 0_u64), (Flag::Raised, 1_u64)] {
        let actual_words =
            <Declaration as RelationDeclaration>::Item::words(FilesystemExecutableRow {
                path: FileId::from(7_u32),
                executable,
            });
        crate::cases::words(&actual_words, &[CellWord::from(7_u64), CellWord::from(bit)]);
    }
    assert_eq!(actual, expected);
}
