// Canonical validated module-prefix future activation is an explicit feature row.
use super::super::contract::{CompilerFeatureExpectedRow, Expected, expected_rows, file, name};
/// Expected `CompilerFeature` rows for these inputs.
const ROWS: &[CompilerFeatureExpectedRow] = &[
    CompilerFeatureExpectedRow {
        file: file("compiler_feature/disabled.py"),
        feature: name("python.future-annotations"),
        enabled: false,
    },
    CompilerFeatureExpectedRow {
        file: file("compiler_feature/input.py"),
        feature: name("python.future-annotations"),
        enabled: true,
    },
];
/// Independent expected source-language compiler mode.
pub(super) fn expected() -> Expected {
    expected_rows(ROWS)
}
