//! Failures reported when decoding a cached answer payload.

use super::types::DiscriminantTag;

/// Why a framed cached answer payload could not be decoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum AnswerCodecError {
    /// Payload ended before a required field was read.
    #[error("cached answer payload is truncated")]
    Truncated,
    /// Payload header bytes did not match the expected framing signature.
    #[error("cached answer payload has an invalid framing header")]
    InvalidHeader,
    /// Payload contained unconsumed trailing bytes after the final field.
    #[error("cached answer payload has unexpected trailing bytes")]
    TrailingBytes,
    /// Payload carried an unrecognized variant discriminant tag.
    #[error("invalid discriminant tag {tag}")]
    InvalidTag {
        /// Unrecognized tag byte.
        tag: DiscriminantTag,
    },
    /// Payload contained non-UTF-8 text bytes.
    #[error("cached answer text is not valid UTF-8")]
    InvalidUtf8,
    /// Payload contained an invalid rule identifier.
    #[error("cached answer rule identifier is invalid")]
    InvalidRuleId,
}
