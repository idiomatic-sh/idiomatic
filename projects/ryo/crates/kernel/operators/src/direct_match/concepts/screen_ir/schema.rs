//! Pre-parse literal and regex screening table IR contracts.

use crate::direct_match::concepts::vm_search::schema::{CompiledByteRegex, CompiledMultiNeedle};
use ryo_relations::table::types::Count;

/// Index into a literal or regex screen pattern table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ScreenId(pub(crate) usize);

/// One single-level SIMD Teddy + per-needle `memmem` case-sensitive literal screening chunk.
#[derive(Clone, Debug)]
pub(crate) struct LiteralChunk {
    /// Kernel-owned single-level SIMD Teddy + per-needle `memmem` index.
    pub(crate) ac: CompiledMultiNeedle,
    /// Global `ScreenId` corresponding to each local pattern ordinal.
    pub(crate) ids: Box<[ScreenId]>,
}

/// Execution lane assigned to one interned literal `ScreenId` for lazy on-demand screening.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LiteralLane {
    /// Single-byte needle checked via `memchr::memchr`.
    Byte(u8),
    /// Non-ASCII sentinel checked via `!src.is_ascii()`.
    NonAscii,
    /// Single-level multi-needle SIMD Teddy chunk at `chunks[chunk]` and local ordinal `local`.
    Chunk {
        /// Zero-based index into `LiteralScreen::Automaton::chunks`.
        chunk: u16,
        /// Zero-based local pattern ordinal within `chunks[chunk]`.
        local: u8,
    },
}

/// Compiled pack-wide pre-parse literal screening table.
#[derive(Clone, Debug)]
pub(crate) enum LiteralScreen {
    /// Pack has no literal screens.
    Disabled,
    /// Single-level SIMD Teddy chunks paired with `memchr` and non-ASCII lanes.
    Automaton {
        /// Lazy multi-needle SIMD Teddy chunks scanned at most once per file on demand.
        chunks: Box<[LiteralChunk]>,
        /// Dense per-`ScreenId` execution lane dispatch table.
        lanes: Box<[LiteralLane]>,
        /// Total number of distinct literal screen bits.
        pattern_count: Count,
    },
}

/// Fast whole-file byte guard evaluated before running a `CompiledByteRegex`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum RegexByteGuard {
    /// Run the compiled byte regex directly.
    None,
    /// Reject pure-ASCII files in O(N) via `!src.is_ascii()` before running the regex.
    NonAscii,
    /// Reject files containing only printable ASCII + `\t`/`\n`/`\r` before running the regex.
    NonPrintableOrNonAscii,
    /// Short-circuit to matched if the file contains `\` or any non-ASCII byte; otherwise run the pure CI regex.
    OrBackslashOrNonAscii,
}

/// One pre-parse regex screen pattern (strictly 2 variants).
#[derive(Clone, Debug)]
pub(crate) enum RegexScreenEntry {
    /// Byte regex optionally guarded by a fast ASCII/control-char byte scan.
    ByteRegex {
        /// Precompiled byte regular expression.
        regex: CompiledByteRegex,
        /// Fast whole-file byte guard checked before running `regex`.
        guard: RegexByteGuard,
    },
    /// Minimum single-line byte length requirement (`memchr_iter(b'\n', src)`).
    MinLineLen(Count),
}

/// Compiled pack-wide pre-parse regex screening table.
#[derive(Clone, Debug)]
pub(crate) enum RegexScreen {
    /// Pack has no regex screens.
    Disabled,
    /// Active dense table of live regex screen entries.
    Patterns(Box<[RegexScreenEntry]>),
}
