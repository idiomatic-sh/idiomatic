//! The extras that carry text in the CSS kind samples.

use super::types::{Content, Extra};

/// What `extra` is to the readers.
#[must_use = "discarding the returned value drops computed data"]
pub(crate) const fn content(extra: Extra) -> Content {
    match extra {
        Extra::Comment => Content::Read,
        Extra::ByteOrderMark | Extra::Error => Content::Kept,
    }
}
