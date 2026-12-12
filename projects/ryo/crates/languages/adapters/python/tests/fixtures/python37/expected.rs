// PEP 695 type alias statements are unsupported in 3.7. The diagnostic
// covers only the `type` keyword and leaves the syntax tree intact.
use super::super::contract::{
    Expected, SyntaxErrorExpectedRow, expected_rows, file, name, node, span,
};

/// Exact target-specific diagnostic for the configured reader.
pub(super) fn expected() -> Expected {
    expected_rows(&[SyntaxErrorExpectedRow {
        id: node(2_147_483_648),
        message: name("Cannot use `type` alias statement on Python 3.7 (syntax was added in Python 3.12)"),
        phase: name("validation"),
        impact: name("preserved"),
        code: name("unsupported-syntax"),
        file: file("python37/input.py"),
        span: span((1, 1), (1, 5)),
    }])
}
