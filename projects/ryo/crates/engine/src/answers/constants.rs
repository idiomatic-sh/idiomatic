//! Radix-32 tree chunk geometry constants for persistent answer word storage.

/// Radix shift per tree level (`2^5 = 32` slots per node).
pub(super) const CHUNK_BITS: u32 = 5_u32;

/// Fixed branching factor (`32`) for persistent prefix-sharing word storage.
pub(super) const CHUNK_WIDTH: usize = 1_usize << CHUNK_BITS;

/// Index mask (`31`) within one chunk or branch level.
pub(super) const CHUNK_MASK: usize = CHUNK_WIDTH - 1_usize;
