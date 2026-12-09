//! Data types for lossless tree event writers and valid UTF-8 source prefixes.

use crate::author::concepts::element_reads::types::TableBuilder;
use ryo_table::{NameText, Offset};

/// Internal cursor state backing `Lossless`.
#[derive(Debug)]
pub(super) struct LosslessState<'b, 'w> {
    /// Backing builder receiving nodes, tokens, and gap tokens.
    pub builder: &'b mut TableBuilder<'w>,
    /// Exclusive ending byte offset of the last written token.
    pub end: Offset,
}

/// Lossless tree cursor pairing a `TableBuilder` with the exclusive end of the last emitted token.
#[derive(Debug)]
pub struct Lossless<'b, 'w>(LosslessState<'b, 'w>);

impl<'b, 'w> From<LosslessState<'b, 'w>> for Lossless<'b, 'w> {
    #[inline]
    fn from(state: LosslessState<'b, 'w>) -> Self {
        Self(state)
    }
}

impl<'b, 'w> AsRef<LosslessState<'b, 'w>> for Lossless<'b, 'w> {
    #[inline]
    fn as_ref(&self) -> &LosslessState<'b, 'w> {
        &self.0
    }
}

impl<'b, 'w> AsMut<LosslessState<'b, 'w>> for Lossless<'b, 'w> {
    #[inline]
    fn as_mut(&mut self) -> &mut LosslessState<'b, 'w> {
        &mut self.0
    }
}

/// Valid UTF-8 prefix of a file's raw bytes up to the first non-UTF-8 byte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReadableText<'a>(pub NameText<'a>);
