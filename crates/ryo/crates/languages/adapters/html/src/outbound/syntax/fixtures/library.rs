//! The library of the `swc_html_parser` adapter, as the conformance reads it: the walk of its own tree.

use crate::fixtures::contract::{LibraryWalk, OracleRows};
use serde_json::Value;

/// Function comparing emitted tree rows against an independent parse5 DOM reference.
pub(crate) type HtmlOracle = fn(&OracleRows, &Value) -> Vec<String>;

/// How the library walks its own tree of a file: what the conformance holds our tree to the shape of.
#[must_use = "returns the independent parser tree walk function"]
pub(crate) fn walk() -> LibraryWalk {
    crate::outbound::syntax::adapters::swc_html_parser::fixtures::walk::walked
}

/// How the independent parse5 reference checks emitted syntax rows.
#[must_use = "returns the independent parse5 DOM oracle comparator"]
pub(crate) fn oracle() -> HtmlOracle {
    crate::outbound::syntax::adapters::swc_html_parser::fixtures::oracle::against
}
