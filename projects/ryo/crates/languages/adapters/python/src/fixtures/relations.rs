//! Placeholder for local fixture relation expectations; full relation conformance runs in `tests/conformance.rs`.

use super::contract::{Expected, Unfilled};

mod syntax_tree;

/// Returns local relation expectations for unit-test fixture wiring.
#[must_use = "caller assembles the fixture bundle from these entries"]
pub(super) fn expected() -> Vec<Expected> {
    vec![syntax_tree::expected()]
}

/// Returns local unfilled column reasons for unit-test fixture wiring.
#[must_use = "caller assembles the fixture bundle from these entries"]
pub(super) fn unfilled() -> Vec<Unfilled> {
    Vec::new()
}
