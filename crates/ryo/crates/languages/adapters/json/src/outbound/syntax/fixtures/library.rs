//! Independent parser library fixtures for JSON conformance: library tree walk and standard oracle.

use crate::fixtures::contract::{LibraryWalk, Oracle};

/// Independent tree walk over `jsonc_parser`'s own AST.
#[must_use = "returns the independent library tree walk function"]
pub(crate) fn walk() -> LibraryWalk {
    crate::outbound::syntax::adapters::jsonc_parser::fixtures::walk::walked
}

/// Independent JSON value oracle backed by `serde_json`.
#[must_use = "returns the independent serde_json semantic oracle function"]
pub(crate) fn oracle() -> Oracle {
    crate::outbound::syntax::adapters::jsonc_parser::fixtures::oracle::oracle
}
