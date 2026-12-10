//! The library of the `cssparser` adapter, as the conformance reads it: the walk of its own tree, and its own reading of the file.

use crate::fixtures::contract::{LibraryWalk, Oracle};

/// How the library walks its own tree of a file: what the conformance holds our tree to the shape of.
pub(crate) fn walk() -> LibraryWalk {
    crate::outbound::syntax::adapters::cssparser::fixtures::walk::walked
}

/// How the library reads the document of a file: what the conformance holds the rows to.
pub(crate) fn oracle() -> Oracle {
    crate::outbound::syntax::adapters::cssparser::fixtures::oracle::oracle
}
