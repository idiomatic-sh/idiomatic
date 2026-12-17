//! Domain types returned by [`super::interface::SourceReadServicePort`].

use ryo_language::author::types::{Bytes};

/// Source bytes read lazily for cross-file span location.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProjectSource {
    /// File bytes read cleanly from the backing source.
    Bytes(Bytes),
    /// File bytes are unavailable or could not be read.
    Unavailable,
}
