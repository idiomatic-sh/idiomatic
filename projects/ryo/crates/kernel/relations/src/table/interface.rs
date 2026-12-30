//! Contract for measured table primitive operations.

use super::types::{ByteSpan, Offset};

/// Measured primitive operations over byte offsets and spans.
pub trait TableServicePort {
    /// Construct a `ByteSpan` from `start` and `end` offsets.
    fn byte_span(&self, start: Offset, end: Offset) -> ByteSpan;
}
