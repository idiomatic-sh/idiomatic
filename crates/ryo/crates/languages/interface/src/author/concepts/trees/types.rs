//! Data types for lossless tree event writers and valid UTF-8 source prefixes.

use crate::author::concepts::element_reads::types::TableBuilder;
use ryo_table::{NameText, Offset};

/// Lossless tree cursor pairing a `TableBuilder` with the exclusive end of the last emitted token.
#[derive(Debug)]
pub struct Lossless<'b, 'w> {
    /// Backing builder receiving nodes, tokens, and gap tokens.
    builder: &'b mut TableBuilder<'w>,
    /// Exclusive ending byte offset of the last written token.
    end: Offset,
}

impl<'b, 'w> Lossless<'b, 'w> {
    /// Creates a `Lossless` cursor starting at byte offset `start`.
    #[inline]
    pub(super) const fn new(builder: &'b mut TableBuilder<'w>, start: Offset) -> Self {
        Self {
            builder,
            end: start,
        }
    }

    /// Returns the exclusive ending offset reached so far.
    #[inline]
    pub(super) const fn end(&self) -> Offset {
        self.end
    }

    /// Updates the exclusive ending offset reached so far.
    #[inline]
    pub(super) const fn set_end(&mut self, end: Offset) {
        self.end = end;
    }

    /// Borrows the underlying `TableBuilder` mutably.
    #[inline]
    pub(super) const fn builder_mut(&mut self) -> &mut TableBuilder<'w> {
        self.builder
    }
}

/// Valid UTF-8 prefix of a file's raw bytes up to the first non-UTF-8 byte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReadableText<'a>(pub NameText<'a>);
