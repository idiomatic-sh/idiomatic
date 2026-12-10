//! Expected `syntax_tree` relation fixture entry for local fixture wiring.

use super::super::contract::Expected;

/// Returns the local `syntax_tree` expectation entry.
#[must_use = "caller gathers relation expectations into the fixture bundle"]
pub(super) fn expected() -> Expected {
    Expected
}
