//! The library of the `oxc_parser` adapter, as tests read it: direct walk and oracle hooks.

use crate::domain::syntax::types::Kind;
use crate::fixtures::reading::Cell;

/// How the library walks its own tree of a file.
#[must_use = "caller invokes the returned walk function on sample source"]
pub(crate) fn walk() -> fn(&str) -> Vec<(Kind, String)> {
    crate::outbound::syntax::adapters::oxc_parser::fixtures::walk::walked
}

/// How the library compares its oracle view of a file.
#[must_use = "caller invokes the returned oracle function on sample source"]
pub(crate) fn oracle() -> fn(&str, &[Vec<Cell>]) -> Vec<String> {
    crate::outbound::syntax::adapters::oxc_parser::fixtures::oracle::oracle
}
