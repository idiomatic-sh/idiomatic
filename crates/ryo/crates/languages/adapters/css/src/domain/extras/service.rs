//! The `extras` service: free functions named by verb over the domain's types, with no IO and no ports. It says which extras carry
//! text of the stylesheet a relation reads.

use super::types::{Content, Extra};

/// What `extra` is to the readers.
#[must_use = "discarding the returned value drops computed data"]
pub(crate) const fn content(extra: Extra) -> Content {
    match extra {
        Extra::Comment => Content::Read,
        Extra::ByteOrderMark | Extra::Error => Content::Kept,
    }
}
