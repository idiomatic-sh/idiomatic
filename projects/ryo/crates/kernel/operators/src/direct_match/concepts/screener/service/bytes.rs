//! Unified chunked 8-byte SWAR `FileByteProfile`, char-class, Aho-Corasick chunk, and regex matchers.

use crate::direct_match::concepts::screener::types::FileByteProfile;
use crate::direct_match::concepts::vm_ir::schema::CompiledRegex;
use crate::direct_match::concepts::vm_ir::search::MultiNeedleMatch;
use crate::direct_match::schema::internal::{CiLiteralChunk, RegexScreenEntry, ScreenId};
use crate::direct_match::schema::{BitWord, SourceBytes};
use ryo_language::Flag;
use std::cmp::Ordering;
use std::str;

/// Chunk size (4 KiB) for incremental on-demand `FileByteProfile` SWAR scans.
const PROFILE_BLOCK_BYTES: usize = 4096;

/// Control bytes (`\t`, `\n`, `\r`) excluded from rare control-byte masks.
const COMMON_CTRL_MASK: u32 = (1_u32 << b'\t') | (1_u32 << b'\n') | (1_u32 << b'\r');

/// Outcome of advancing a `FileByteProfile` by one 4 KiB SWAR block.
#[derive(Clone, Copy, PartialEq, Eq)]
enum BlockAdvance {
    /// Another block was scanned and merged into the profile.
    Scanned,
    /// The entire source buffer has already been scanned.
    Exhausted,
}

/// Outcome of pre-checking a `RegexScreenEntry::CharClass` against `FileByteProfile`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CharClassProfileHit {
    /// A matching ASCII control byte was already observed (guaranteed match).
    ControlByte,
    /// No control byte matched, but a matching UTF-8 lead byte exists (verify Unicode scalar ranges).
    MayHaveUnicode,
    /// Neither a matching control byte nor any matching UTF-8 lead byte exists in the file.
    Absent,
}

/// Convert a two-word `[u64; 2]` 128-bit mask into a `u128`.
#[inline]
pub(super) fn u128_from_pair(pair: [u64; 2]) -> u128 {
    u128::from(pair[0]) | (u128::from(pair[1]) << 64_u32)
}

/// Test whether an ASCII byte is present in a 128-bit ASCII bitset.
#[inline]
pub(super) fn ascii_mask_contains(mask: &[u64; 2], byte: u8) -> Flag {
    if byte < 128 {
        let word_idx = usize::from(byte >> 6_u8);
        if let Some(&word) = mask.get(word_idx)
            && (word & (1_u64 << (byte & 63_u8))) != 0
        {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Carry-free 8-byte SWAR zero-byte lane detector returning `0x80` in every zero lane and `0x00` elsewhere.
#[inline]
const fn swar_zero_lanes(word: u64) -> u64 {
    let low7 = word & 0x7F7F_7F7F_7F7F_7F7F;
    !((low7 + 0x7F7F_7F7F_7F7F_7F7F) | word | 0x7F7F_7F7F_7F7F_7F7F)
}

/// Reset `profile` for a new file, opting into newline tracking only when `track_line_len` is raised.
#[inline]
pub(super) const fn reset_byte_profile(profile: &mut FileByteProfile, track_line_len: Flag) {
    profile.present_ascii = 0;
    profile.present_high = 0;
    profile.scanned_up_to = 0;
    profile.cur_line_len = 0;
    profile.max_line_len = 0;
    profile.track_line_len = track_line_len;
}

/// Cohesive lazy 4 KiB SWAR scanner advancing a `FileByteProfile` on demand over `src`.
pub(super) struct ByteProfileScanner<'a> {
    /// Mutable per-file byte profile cursor and bitmasks.
    pub(super) profile: &'a mut FileByteProfile,
    /// Borrowed source bytes for the file currently being screened.
    pub(super) src: SourceBytes<'a>,
}

impl ByteProfileScanner<'_> {
    /// Scan one block in an 8-byte SWAR sweep recording exact ASCII (`0..128`) and high (`128..256`) byte presence.
    fn scan_block_basic(&mut self, block: &[u8]) {
        let mut ascii = self.profile.present_ascii;
        let mut high_bytes = self.profile.present_high;
        let (chunks, rem) = block.as_chunks::<8>();
        for &chunk in chunks {
            let word = u64::from_le_bytes(chunk);
            if (word & 0x8080_8080_8080_8080) == 0 {
                ascii |= (1_u128 << chunk[0])
                    | (1_u128 << chunk[1])
                    | (1_u128 << chunk[2])
                    | (1_u128 << chunk[3])
                    | (1_u128 << chunk[4])
                    | (1_u128 << chunk[5])
                    | (1_u128 << chunk[6])
                    | (1_u128 << chunk[7]);
            } else {
                for byte in chunk {
                    if byte < 128 {
                        ascii |= 1_u128 << byte;
                    } else {
                        high_bytes |= 1_u128 << (byte - 128);
                    }
                }
            }
        }
        for &byte in rem {
            if byte < 128 {
                ascii |= 1_u128 << byte;
            } else {
                high_bytes |= 1_u128 << (byte - 128);
            }
        }
        self.profile.present_ascii = ascii;
        self.profile.present_high = high_bytes;
    }

    /// Scan one block in an 8-byte SWAR sweep recording byte presence and tracking maximum line length.
    fn scan_block_with_line_len(&mut self, block: &[u8]) {
        let mut ascii = self.profile.present_ascii;
        let mut high_bytes = self.profile.present_high;
        let mut cur_line = self.profile.cur_line_len;
        let mut max_line = self.profile.max_line_len;
        let (chunks, rem) = block.as_chunks::<8>();
        for &chunk in chunks {
            let word = u64::from_le_bytes(chunk);
            if (word & 0x8080_8080_8080_8080) == 0 {
                ascii |= (1_u128 << chunk[0])
                    | (1_u128 << chunk[1])
                    | (1_u128 << chunk[2])
                    | (1_u128 << chunk[3])
                    | (1_u128 << chunk[4])
                    | (1_u128 << chunk[5])
                    | (1_u128 << chunk[6])
                    | (1_u128 << chunk[7]);
            } else {
                for byte in chunk {
                    if byte < 128 {
                        ascii |= 1_u128 << byte;
                    } else {
                        high_bytes |= 1_u128 << (byte - 128);
                    }
                }
            }
            if swar_zero_lanes(word ^ 0x0A0A_0A0A_0A0A_0A0A) == 0 {
                cur_line += 8;
            } else {
                for byte in chunk {
                    if byte == b'\n' {
                        if cur_line > max_line {
                            max_line = cur_line;
                        }
                        cur_line = 0;
                    } else {
                        cur_line += 1;
                    }
                }
            }
        }
        for &byte in rem {
            if byte < 128 {
                ascii |= 1_u128 << byte;
            } else {
                high_bytes |= 1_u128 << (byte - 128);
            }
            if byte == b'\n' {
                if cur_line > max_line {
                    max_line = cur_line;
                }
                cur_line = 0;
            } else {
                cur_line += 1;
            }
        }
        self.profile.present_ascii = ascii;
        self.profile.present_high = high_bytes;
        self.profile.cur_line_len = cur_line;
        self.profile.max_line_len = max_line.max(cur_line);
    }

    /// Advance the profile cursor by at most one 4 KiB SWAR block.
    #[inline]
    fn advance_block(&mut self) -> BlockAdvance {
        let start = self.profile.scanned_up_to;
        if start >= self.src.0.len() {
            return BlockAdvance::Exhausted;
        }
        let end = start
            .saturating_add(PROFILE_BLOCK_BYTES)
            .min(self.src.0.len());
        let Some(block) = self.src.0.get(start..end) else {
            return BlockAdvance::Exhausted;
        };
        if self.profile.track_line_len == Flag::Raised {
            self.scan_block_with_line_len(block);
        } else {
            self.scan_block_basic(block);
        }
        self.profile.scanned_up_to = end;
        BlockAdvance::Scanned
    }

    /// Test whether any byte in `ascii_mask` (`0..128`) or `high_mask` (`128..256`) occurs in `self.src`,
    /// stopping at the end of the first 4 KiB block where a matching bit becomes set.
    #[inline]
    pub(super) fn has_any_mask(&mut self, ascii_mask: u128, high_mask: u128) -> Flag {
        if ascii_mask == 0 && high_mask == 0 {
            return Flag::Lowered;
        }
        loop {
            if (self.profile.present_ascii & ascii_mask) != 0
                || (self.profile.present_high & high_mask) != 0
            {
                return Flag::Raised;
            }
            if self.advance_block() == BlockAdvance::Exhausted {
                return Flag::Lowered;
            }
        }
    }

    /// Test whether `self.src` contains a single line of at least `min_len` bytes, stopping as soon as
    /// `max_line_len >= min_len`.
    #[inline]
    pub(super) fn has_line_at_least(&mut self, min_len: usize) -> Flag {
        loop {
            if self.profile.max_line_len >= min_len {
                return Flag::Raised;
            }
            if self.advance_block() == BlockAdvance::Exhausted {
                return Flag::Lowered;
            }
        }
    }

    /// Pre-check a `RegexScreenEntry::CharClass` against observed control bytes and UTF-8 lead bytes.
    #[inline]
    pub(super) fn check_char_class(
        &mut self,
        control_mask: u32,
        unicode_lead_mask: [u64; 2],
    ) -> CharClassProfileHit {
        let ctrl_bits = u128::from(control_mask & !COMMON_CTRL_MASK);
        let lead_bits = u128_from_pair(unicode_lead_mask);
        if ctrl_bits == 0 {
            if lead_bits == 0 {
                return CharClassProfileHit::Absent;
            }
            loop {
                if (self.profile.present_high & lead_bits) != 0 {
                    return CharClassProfileHit::MayHaveUnicode;
                }
                if self.advance_block() == BlockAdvance::Exhausted {
                    return CharClassProfileHit::Absent;
                }
            }
        }
        loop {
            if (self.profile.present_ascii & ctrl_bits) != 0 {
                return CharClassProfileHit::ControlByte;
            }
            if self.advance_block() == BlockAdvance::Exhausted {
                return if lead_bits != 0 && (self.profile.present_high & lead_bits) != 0 {
                    CharClassProfileHit::MayHaveUnicode
                } else {
                    CharClassProfileHit::Absent
                };
            }
        }
    }
}

/// Scan `src` completely and return `(rare_ctrl_mask, has_non_ascii, max_line_len)` (unit tests only).
#[cfg(test)]
pub(super) fn scan_full_byte_profile_for_test(
    src: SourceBytes<'_>,
    track_line_len: Flag,
) -> (u32, Flag, usize) {
    let mut profile = FileByteProfile::empty();
    reset_byte_profile(&mut profile, track_line_len);
    let mut scanner = ByteProfileScanner {
        profile: &mut profile,
        src,
    };
    while scanner.advance_block() == BlockAdvance::Scanned {}
    let low32 = u32::try_from(profile.present_ascii & u128::from(u32::MAX)).unwrap_or(0);
    let rare_ctrl = low32 & !COMMON_CTRL_MASK;
    let non_ascii = if profile.present_high != 0 {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    (rare_ctrl, non_ascii, profile.max_line_len)
}

/// Scan one ASCII case-insensitive chunk using `find_first` + bounded O(N) overlapping tail scan.
#[inline]
pub(super) fn scan_ci_chunk(
    chunk: &CiLiteralChunk,
    src: SourceBytes<'_>,
    present_bits: &mut [BitWord],
) {
    let MultiNeedleMatch::Found { pattern, resume_at } =
        chunk.ac.find_first(src.0, chunk.max_pat_len)
    else {
        return;
    };
    let mut seen = 0_u64;
    let all = chunk.local_all;
    if pattern < 64 {
        seen |= 1_u64 << pattern;
    }
    if seen != all
        && let Some(tail) = src.0.get(resume_at..)
    {
        for pat in chunk.ac.overlapping_patterns(tail) {
            if pat < 64 {
                seen |= 1_u64 << pat;
                if seen == all {
                    break;
                }
            }
        }
    }
    record_seen_bits(seen, &chunk.ids, present_bits);
}

/// Mark every global `ScreenId` corresponding to a set bit in `seen` into `present_bits`.
#[inline]
pub(super) fn record_seen_bits(mut seen: u64, ids: &[ScreenId], present_bits: &mut [BitWord]) {
    while seen != 0 {
        let Ok(bit) = usize::try_from(seen.trailing_zeros()) else {
            break;
        };
        seen &= seen - 1;
        if let Some(&id) = ids.get(bit)
            && let Some(word) = present_bits.get_mut(id.0 >> 6_u32)
        {
            word.0 |= 1_u64 << (id.0 & 63);
        }
    }
}

/// Inspect only the non-ASCII lanes of an 8-byte SWAR chunk for sorted Unicode range matches.
#[inline]
fn chunk_has_unicode_lead(
    src: SourceBytes<'_>,
    base: usize,
    mut high_bits: u64,
    unicode_lead_mask: &[u64; 2],
    unicode_ranges: &[(char, char)],
) -> Flag {
    while high_bits != 0 {
        let Ok(bit) = usize::try_from(high_bits.trailing_zeros()) else {
            break;
        };
        let lane = bit >> 3_u32;
        high_bits &= !(0x80_u64 << (lane << 3_u32));
        let Some(tail) = src.0.get(base + lane..) else {
            continue;
        };
        let Some(&byte) = tail.first() else {
            continue;
        };
        if byte < 0x80 {
            continue;
        }
        let idx = byte - 0x80;
        if unicode_lead_mask
            .get(usize::from(idx >> 6_u8))
            .is_none_or(|&word| (word & (1_u64 << (idx & 63_u8))) == 0)
        {
            continue;
        }
        let width = match byte {
            0xC2..=0xDF => 2_usize,
            0xE0..=0xEF => 3_usize,
            0xF0..=0xF4 => 4_usize,
            _ => continue,
        };
        let Some(window) = tail.get(..width) else {
            continue;
        };
        if let Ok(text) = str::from_utf8(window)
            && let Some(ch) = text.chars().next()
            && unicode_ranges
                .binary_search_by(|&(lo, hi)| {
                    if ch < lo {
                        Ordering::Greater
                    } else if ch > hi {
                        Ordering::Less
                    } else {
                        Ordering::Equal
                    }
                })
                .is_ok()
        {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Evaluate Unicode scalar ranges of `RegexScreenEntry::CharClass` after `FileByteProfile` confirms a matching lead byte.
fn scan_unicode_char_class(
    src: SourceBytes<'_>,
    unicode_lead_mask: &[u64; 2],
    unicode_ranges: &[(char, char)],
) -> Flag {
    if unicode_ranges.is_empty() {
        return Flag::Lowered;
    }
    let (chunks, rem) = src.0.as_chunks::<8>();
    for (chunk_idx, &chunk) in chunks.iter().enumerate() {
        let word = u64::from_le_bytes(chunk);
        let high_bits = word & 0x8080_8080_8080_8080;
        if high_bits != 0
            && chunk_has_unicode_lead(
                src,
                chunk_idx * 8,
                high_bits,
                unicode_lead_mask,
                unicode_ranges,
            ) == Flag::Raised
        {
            return Flag::Raised;
        }
    }
    let rem_base = chunks.len() * 8;
    let mut rem_high_bits = 0_u64;
    for (rem_idx, &byte) in rem.iter().enumerate() {
        if byte >= 0x80 {
            rem_high_bits |= 0x80_u64 << (rem_idx << 3_u32);
        }
    }
    if rem_high_bits != 0
        && chunk_has_unicode_lead(
            src,
            rem_base,
            rem_high_bits,
            unicode_lead_mask,
            unicode_ranges,
        ) == Flag::Raised
    {
        return Flag::Raised;
    }
    Flag::Lowered
}

/// Evaluate a non-CI regex screen entry against `src` using the shared lazy `FileByteProfile`.
pub(super) fn regex_screen_matches(
    entry: &RegexScreenEntry,
    src: SourceBytes<'_>,
    profile: &mut FileByteProfile,
) -> Flag {
    let mut scanner = ByteProfileScanner { profile, src };
    match entry {
        RegexScreenEntry::General(regex) => regex.is_match(src.0),
        RegexScreenEntry::Unused
        | RegexScreenEntry::CiAscii(_)
        | RegexScreenEntry::CiAsciiEscape(_) => Flag::Lowered,
        RegexScreenEntry::AsciiMask(mask) => scanner.has_any_mask(u128_from_pair(*mask), 0),
        RegexScreenEntry::MinLineLen(min_len) => scanner.has_line_at_least(min_len.0),
        RegexScreenEntry::CharClass {
            control_mask,
            unicode_lead_mask,
            unicode_ranges,
        } => match scanner.check_char_class(*control_mask, *unicode_lead_mask) {
            CharClassProfileHit::ControlByte => Flag::Raised,
            CharClassProfileHit::MayHaveUnicode => {
                scan_unicode_char_class(src, unicode_lead_mask, unicode_ranges)
            }
            CharClassProfileHit::Absent => Flag::Lowered,
        },
        RegexScreenEntry::NonPrintable {
            control_mask,
            needs_non_ascii,
            regex,
        } => {
            let ctrl_bits = u128::from(*control_mask & !COMMON_CTRL_MASK);
            let high_mask = if *needs_non_ascii == Flag::Raised {
                u128::MAX
            } else {
                0
            };
            if scanner.has_any_mask(ctrl_bits, high_mask) == Flag::Raised {
                regex.is_match(src.0)
            } else {
                Flag::Lowered
            }
        }
    }
}

/// Evaluate a compiled token regex against `hay`.
pub(super) fn compiled_regex_matches(regex: &CompiledRegex, hay: SourceBytes<'_>) -> Flag {
    let matched = match regex {
        CompiledRegex::StartsWith(prefix) => hay.0.starts_with(prefix),
        CompiledRegex::EndsWith(suffix) => hay.0.ends_with(suffix),
        CompiledRegex::ExactOneOf(set) => set.iter().any(|word| word.as_ref() == hay.0),
        CompiledRegex::SingleByteClass(mask) => {
            hay.0.len() == 1
                && hay
                    .0
                    .first()
                    .is_some_and(|&byte| ascii_mask_contains(mask, byte) == Flag::Raised)
        }
        CompiledRegex::PrefixAsciiClass(detail) => {
            hay.0.starts_with(&detail.prefix)
                && hay.0.len() >= detail.prefix.len() + usize::from(detail.min_rep)
                && hay.0.get(detail.prefix.len()..).is_some_and(|tail| {
                    tail.iter()
                        .all(|&byte| ascii_mask_contains(&detail.class, byte) == Flag::Raised)
                })
        }
        CompiledRegex::AnyAsciiOrWords(detail) => {
            hay.0
                .iter()
                .any(|&byte| ascii_mask_contains(&detail.mask, byte) == Flag::Raised)
                || detail
                    .words
                    .iter()
                    .any(|word| memchr::memmem::find(hay.0, word).is_some())
        }
        CompiledRegex::StartsWithOneOf(detail) => {
            if hay.0.len() < detail.min_len {
                false
            } else if detail.has_first_byte == Flag::Raised
                && let Some(&byte) = hay.0.first()
                && ascii_mask_contains(&detail.first_byte, byte) == Flag::Lowered
            {
                false
            } else {
                detail
                    .prefixes
                    .iter()
                    .any(|prefix| hay.0.starts_with(prefix))
            }
        }
        CompiledRegex::Full(detail) => {
            if hay.0.len() < detail.min_len {
                false
            } else if detail.has_first_byte == Flag::Raised
                && let Some(&byte) = hay.0.first()
                && ascii_mask_contains(&detail.first_byte, byte) == Flag::Lowered
            {
                false
            } else {
                detail.regex.is_match(hay.0) == Flag::Raised
            }
        }
    };
    if matched { Flag::Raised } else { Flag::Lowered }
}
