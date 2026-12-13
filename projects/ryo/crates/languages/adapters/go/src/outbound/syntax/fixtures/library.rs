//! The library of the `tree_sitter_go` adapter, as the conformance reads it: the walk of its own tree, its own reading of the file, and
//! the roles it gives the elements.

use crate::fixtures::contract::{LibraryWalk, Oracle};

/// How the library walks its own tree of a file: what the conformance holds our tree to the shape of.
#[must_use = "returns a value that should be used by the caller"]
pub(crate) fn walk() -> LibraryWalk {
    crate::outbound::syntax::adapters::tree_sitter_go::fixtures::walk::walked
}

/// How the library reads the document of a file: what the conformance holds the rows to.
#[must_use = "returns a value that should be used by the caller"]
pub(crate) fn oracle() -> Oracle {
    crate::outbound::syntax::adapters::tree_sitter_go::fixtures::oracle::oracle
}

/// The library's tree of `text` as plain data in the words of Go: what the services of the domain are run on; none on a grammar version mismatch
/// or when the library gives no tree.
#[must_use = "returns a value that should be used by the caller"]
pub(crate) fn concreted(text: &str) -> Option<crate::domain::grammar::types::Concrete<'_>> {
    crate::outbound::syntax::adapters::tree_sitter_go::fixtures::concreted(
        crate::domain::grammar::types::GoText(text),
    )
}
