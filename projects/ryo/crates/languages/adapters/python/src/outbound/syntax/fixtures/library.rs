//! The library of the `ruff_python_parser` adapter, as tests read it: walk, oracle, and sources.
use crate::domain::syntax::types::Kind;
use std::io::Result as IoResult;

/// How the library walks its own tree of a file.
#[must_use = "caller invokes the returned walk function on sample source"]
pub(crate) fn walk() -> fn(&str) -> Vec<(Kind, String)> {
    crate::outbound::syntax::adapters::ruff_python_parser::fixtures::walk::walked
}

/// How the library compares its oracle view of a file.
#[must_use = "caller invokes the returned oracle function on sample source"]
pub(crate) fn oracle() -> fn(&str) -> Vec<String> {
    crate::outbound::syntax::adapters::ruff_python_parser::fixtures::oracle::oracle
}

/// Every Python source under the language's fixtures, with its path under them.
///
/// # Errors
///
/// When a fixture folder or file cannot be read.
pub(crate) fn fixture_sources() -> IoResult<Vec<(String, Vec<u8>)>> {
    crate::outbound::syntax::adapters::ruff_python_parser::fixtures::sources::fixture_sources()
}
