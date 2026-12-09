//! Failures reported when decoding a cached answer payload.

/// Why a framed cached answer payload could not be decoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum AnswerCodecError {
    /// Payload ended before a required field was read.
    #[error("cached answer payload is truncated")]
    Truncated,
    /// Payload carried an unsupported format version.
    #[error("unsupported cached answer format version {version}")]
    UnsupportedVersion {
        /// Version byte read from the payload header.
        version: u8,
    },
    /// Payload carried an unrecognized variant discriminant tag.
    #[error("invalid discriminant tag {tag}")]
    InvalidTag {
        /// Unrecognized tag byte.
        tag: u8,
    },
    /// Payload contained non-UTF-8 text bytes.
    #[error("cached answer text is not valid UTF-8")]
    InvalidUtf8,
    /// Payload contained an invalid rule identifier.
    #[error("cached answer rule identifier is invalid")]
    InvalidRuleId,
}
