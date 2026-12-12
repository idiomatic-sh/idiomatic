// A global declaration after an annotation, a walrus in that annotation,
// and a late future import preserve the AST and report in pass order.
use super::super::contract::{
    Expected, SyntaxErrorExpectedRow, expected_rows, file, name, node, span,
};

/// Whole-file diagnostic rows before the parser passes were measured.
pub(super) fn expected() -> Expected {
    expected_rows(&[
        SyntaxErrorExpectedRow {
            id: node(2_147_483_648),
            message: name("annotated name `x` can't be global"),
            phase: name("validation"),
            impact: name("preserved"),
            code: name("annotated-global"),
            file: file("semantic_diagnostics/input.py"),
            span: span((2, 1), (2, 2)),
        },
        SyntaxErrorExpectedRow {
            id: node(2_147_483_649),
            message: name("named expression cannot be used within a type annotation"),
            phase: name("parse"),
            impact: name("preserved"),
            code: name("parser-error"),
            file: file("semantic_diagnostics/input.py"),
            span: span((2, 5), (2, 16)),
        },
        SyntaxErrorExpectedRow {
            id: node(2_147_483_650),
            message: name("from __future__ imports must occur at the beginning of the file"),
            phase: name("validation"),
            impact: name("preserved"),
            code: name("future-directive-invalid"),
            file: file("semantic_diagnostics/input.py"),
            span: span((4, 1), (4, 32)),
        },
    ])
}
