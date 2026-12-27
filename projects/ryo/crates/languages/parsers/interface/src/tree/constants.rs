//! Checked coordinate conversion helpers and sibling labels for flat preorder trees.

use super::errors::ParseError;
use super::schema::{NodeIndex, SourceOffset};
use super::types::SiblingPosition;

/// Convert a `usize` byte offset into a checked compact [`SourceOffset`].
///
/// # Errors
/// Returns [`ParseError::SourceTooLarge`] when `byte_pos > u32::MAX`.
#[inline]
pub fn checked_offset(byte_pos: usize) -> Result<SourceOffset, ParseError> {
    SourceOffset::try_from(byte_pos)
}

/// Convert a `usize` preorder node index into a checked compact [`NodeIndex`] (`< NO_NODE`).
///
/// # Errors
/// Returns [`ParseError::NodeIndexOverflow`] when `index >= NO_NODE`.
#[inline]
pub fn checked_node_index(index: usize) -> Result<NodeIndex, ParseError> {
    NodeIndex::try_from(index)
}

/// Convert a compact [`SourceOffset`] into `usize` without lossy fallbacks.
///
/// # Errors
/// Returns [`ParseError::SourceTooLarge`] if `offset` does not fit in `usize`.
#[inline]
pub fn offset_to_usize(offset: SourceOffset) -> Result<usize, ParseError> {
    match usize::try_from(u32::from(offset)) {
        Ok(wide) => Ok(wide),
        Err(_) => Err(ParseError::SourceTooLarge {
            byte_len: usize::MAX,
        }),
    }
}

/// Convert a compact [`NodeIndex`] into `usize` without lossy fallbacks.
///
/// # Errors
/// Returns [`ParseError::NodeIndexOverflow`] if `index` does not fit in `usize`.
#[inline]
pub fn node_index_to_usize(index: NodeIndex) -> Result<usize, ParseError> {
    match usize::try_from(u32::from(index)) {
        Ok(wide) => Ok(wide),
        Err(_) => Err(ParseError::NodeIndexOverflow { index: usize::MAX }),
    }
}

/// Human-readable static label for a [`SiblingPosition`] carried inside invariant errors.
#[inline]
pub(crate) const fn sibling_position_label(position: SiblingPosition) -> &'static str {
    match position {
        SiblingPosition::Only => "only",
        SiblingPosition::First => "first",
        SiblingPosition::Middle => "middle",
        SiblingPosition::Last => "last",
    }
}
