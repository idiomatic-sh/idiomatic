//! Data types for lossless tree event writers and valid UTF-8 source prefixes.

use crate::author::concepts::element_reads::types::TableBuilder;
use ryo_table::table::types::{NameText, Offset};

/// Lossless tree cursor pairing a `TableBuilder` with the exclusive end of the last emitted token.
#[derive(Debug)]
pub struct Lossless<'b, 'w> {
    /// Backing builder receiving nodes, tokens, and gap tokens.
    pub(super) builder: &'b mut TableBuilder<'w>,
    /// Exclusive ending byte offset of the last written token.
    pub(super) end: Offset,
}

/// Valid UTF-8 prefix of a file's raw bytes up to the first non-UTF-8 byte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReadableText<'a>(pub NameText<'a>);
