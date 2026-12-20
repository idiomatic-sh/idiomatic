//! Wire format version labels, framing header constants, and digest sizes for `.ryopack` codecs.

/// Fixed length of frame and payload version identifiers.
pub(crate) const VERSION_BYTES: usize = 5;

/// Snapshot payload emitted by the original codec.
pub(crate) const V1_PAYLOAD: [u8; VERSION_BYTES] = *b"PROG1";

/// Invalidate plans that used a semijoin for counts or shared ordered-match deduplication.
pub(crate) const V3_PAYLOAD: [u8; VERSION_BYTES] = *b"PROG3";

/// Domain separation for cache keys outside the original v1 numbering and format.
pub(crate) const VERSIONED_KEY_PREFIX: &[u8] = b"ryopack-versioned";

/// Immutable v1 frame marker used by the legacy key algorithm.
pub(crate) const V1_FRAME: [u8; VERSION_BYTES] = *b"RYPK\x01";

/// Five-byte header identifying the current `.ryopack` framing version (`RYPK\x01`).
pub(crate) const PACK_FILE_HEADER: [u8; VERSION_BYTES] = V1_FRAME;

/// Byte length of the canonical `blake3` group key embedded inside each `.ryopack` header.
pub(crate) const GROUP_KEY_BYTES: usize = 32;

/// Byte length of a little-endian `u64` length prefix.
pub(crate) const PACK_U64_BYTES: usize = 8;
