//! Failures reported when decoding a cached answer payload.

use super::types::DiscriminantTag;

/// Why a framed cached answer payload could not be decoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum AnswerCodecError {
    /// Payload ended before a required field was read.
    #[error("cached answer payload is truncated")]
    Truncated,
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
