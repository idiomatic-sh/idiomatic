//! Pre-parse literal and regex screening table IR contracts.

use crate::direct_match::concepts::vm_search::schema::{
    CompiledAsciiCiMultiNeedle, CompiledByteRegex, CompiledMultiNeedle,
};
use ryo_language::Flag;
use ryo_relations::table::types::Count;

/// Index into `RegexScreen::Patterns::ci_chunks`, avoiding `u16::MAX` sentinel collisions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ChunkSlot {
    /// Word is not assigned to a case-insensitive chunk.
    Absent,
    /// Zero-based index into `ci_chunks`.
    At(u16),
}

/// Index into a literal or regex screen pattern table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ScreenId(pub(crate) usize);

/// One `<= 64`-pattern 2-level SIMD Teddy + per-needle `Finder` case-sensitive literal screening chunk.
#[derive(Clone, Debug)]
pub(crate) struct LiteralChunk {
    /// Kernel-owned 2-level SIMD Teddy + per-needle `memmem` index.
    pub(crate) ac: CompiledMultiNeedle,
    /// Starting index of this chunk's 8-needle sub-chunk states.
    pub(crate) sub_state_base: u32,
    /// Global `ScreenId` corresponding to each local pattern ordinal.
    pub(crate) ids: Box<[ScreenId]>,
}

/// One `<= 64`-pattern ASCII case-insensitive multi-needle screening chunk.
#[derive(Clone, Debug)]
pub(crate) struct CiLiteralChunk {
    /// Kernel-owned ASCII case-insensitive Aho-Corasick automaton supporting O(N) overlapping scans.
    pub(crate) ac: CompiledAsciiCiMultiNeedle,
    /// Bitmask with all local pattern bits set.
    pub(crate) local_all: u64,
    /// Longest pattern byte length inside this chunk.
    pub(crate) max_pat_len: usize,
    /// Global `ScreenId` corresponding to each local pattern bit.
    pub(crate) ids: Box<[ScreenId]>,
}

/// Byte-profile predicate evaluated in O(1) against the lazy chunked SWAR `FileByteProfile`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ByteProfilePredicate {
    /// Exact presence of a single byte (`0..=255`) in the file.
    Byte(u8),
    /// Presence of any non-ASCII byte (`>= 0x80`) in the file.
    NonAscii,
}

/// Execution lane assigned to one interned literal `ScreenId` for lazy on-demand screening.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LiteralLane {
    /// Multi-needle 2-level SIMD Teddy chunk at `chunks[chunk]` and local pattern ordinal `local`.
    Chunk {
        /// Zero-based index into `LiteralScreen::Automaton::chunks`.
        chunk: u16,
        /// Zero-based local pattern ordinal within `chunks[chunk]`.
        local: u8,
    },
    /// Unified lazy chunked SWAR `FileByteProfile` check.
    ByteProfile(ByteProfilePredicate),
}

/// Compiled pack-wide pre-parse literal screening table.
#[derive(Clone, Debug)]
pub(crate) enum LiteralScreen {
    /// Pack has no literal screens.
    Disabled,
    /// Active length-tiered SIMD Teddy literal screen paired with unified `FileByteProfile` lanes.
    Automaton {
        /// Lazy length-tiered multi-needle SIMD Teddy chunks scanned at most once per file on demand.
        chunks: Box<[LiteralChunk]>,
        /// Dense per-`ScreenId` execution lane dispatch table.
        lanes: Box<[LiteralLane]>,
        /// Total number of distinct literal screen bits.
        pattern_count: Count,
        /// Total number of 8-needle sub-chunk slots across all `chunks`.
        sub_chunk_count: Count,
    },
}

/// One specialized or general pre-parse regex screen pattern.
#[derive(Clone, Debug)]
pub(crate) enum RegexScreenEntry {
    /// General byte regex evaluated lazily via zero-alloc short-circuiting `CompiledByteRegex`.
    General(CompiledByteRegex),
    /// Pruned/unreferenced entry that no live clause queries.
    Unused,
    /// Case-insensitive ASCII word alternation backed by lazy CI chunks.
    CiAscii(Box<[ScreenId]>),
    /// Case-insensitive ASCII word alternation that also passes on non-ASCII/backslash escapes.
    CiAsciiEscape(Box<[ScreenId]>),
    /// 128-bit ASCII byte membership mask checked in O(1) via `FileByteProfile`.
    AsciiMask([u64; 2]),
    /// Minimum single-line byte length requirement.
    MinLineLen(Count),
    /// Specialized control-byte + Unicode scalar range character-class matcher.
    CharClass {
        /// Packed 32-bit mask of ASCII control bytes (`0x00..0x20`) that satisfy the class.
        control_mask: u32,
        /// 128-bit mask over UTF-8 leading bytes (`0x80..=0xFF`).
        unicode_lead_mask: [u64; 2],
        /// Inclusive Unicode scalar ranges satisfying the class.
        unicode_ranges: Box<[(char, char)]>,
    },
    /// Fast control/non-ASCII pre-check guarding a general byte regex.
    NonPrintable {
        /// Packed 32-bit mask of ASCII control bytes (`0x00..0x20`) that may trigger a match.
        control_mask: u32,
        /// Raised when non-ASCII bytes can also trigger a match.
        needs_non_ascii: Flag,
        /// Full byte regex verified only when the pre-check triggers.
        regex: CompiledByteRegex,
    },
}

/// Compiled pack-wide pre-parse regex screening table.
#[derive(Clone, Debug)]
pub(crate) enum RegexScreen {
    /// Pack has no regex screens.
    Disabled,
    /// Active regex screen table with lazy case-insensitive word chunks and individual general regexes.
    Patterns {
        /// Per-`ScreenId` regex screen entries.
        entries: Box<[RegexScreenEntry]>,
        /// Lazy ASCII case-insensitive word chunks.
        ci_chunks: Box<[CiLiteralChunk]>,
        /// Map from CI word ordinal to owning chunk index.
        ci_word_chunk: Box<[ChunkSlot]>,
        /// Total number of distinct CI words.
        ci_word_count: Count,
    },
}
