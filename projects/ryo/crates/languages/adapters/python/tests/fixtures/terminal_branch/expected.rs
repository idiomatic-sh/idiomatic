// One arm returns and the other falls through.
use super::super::contract::{
    Expected, FunctionTerminalExpectedRow, expected_rows, file, name, node, span,
};

/// The joined outcome differs from the outcome of either arm alone.
pub(super) fn expected() -> Expected {
    expected_rows(&[FunctionTerminalExpectedRow {
        id: node(1),
        outcome: name("conditional-return"),
        file: file("terminal_branch/input.py"),
        span: span((1, 1), (5, 13)),
    }])
}
