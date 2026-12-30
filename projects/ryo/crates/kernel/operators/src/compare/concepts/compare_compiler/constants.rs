//! Shared capacity ceilings and reserved identifiers for Stage-2 and Stage-1 compilation.

/// High-water capacity cap for reusable tuple-set encoding byte scratch buffers.
pub(super) const TUPLE_KEY_RETAIN_CAP: usize = 4_096_usize;

/// High-water capacity cap for reusable join-connectivity probe buffers.
pub(super) const PROBE_KEYS_RETAIN_CAP: usize = 64_usize;

/// High-water capacity cap for reusable extract metadata worklist stacks.
pub(super) const EXTRACT_WORK_RETAIN_CAP: usize = 256_usize;

/// UTF-8 byte sequence of the reserved built-in relation that Stage-1 extraction cannot redefine.
pub(super) const RESERVED_FILES_BYTES: [u8; 5] = [b'f', b'i', b'l', b'e', b's'];
