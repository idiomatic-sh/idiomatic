// A dotted import keeps the real alias node and full target when its root is standard.
use super::super::contract::{
    Expected, StandardLibraryImportExpectedRow, expected_rows, file, name, node,
};

/// Expected `StandardLibraryImport` rows for these inputs.
const ROWS: &[StandardLibraryImportExpectedRow] = &[StandardLibraryImportExpectedRow {
    occurrence: node(4),
    target: name("os.path"),
    file: file("standard_library_import/input.py"),
}];

/// Expected rows for `standard_library_import`.
pub(super) fn expected() -> Expected {
    expected_rows(ROWS)
}
