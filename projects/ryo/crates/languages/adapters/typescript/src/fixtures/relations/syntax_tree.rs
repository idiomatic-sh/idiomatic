//! Placeholder `syntax_tree` expectation for unit-test fixture wiring.

use super::super::contract::Expected;

/// Returns a local `syntax_tree` placeholder; full expected rows run in `tests/conformance.rs`.
pub(super) fn expected() -> Expected {
    Expected
}
