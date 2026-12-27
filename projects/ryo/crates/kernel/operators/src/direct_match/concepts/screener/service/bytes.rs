//! SWAR byte, char-class, Aho-Corasick chunk, and regex-screen matchers for `ScreenerService`.

use crate::direct_match::concepts::vm_ir::schema::CompiledRegex;
use crate::direct_match::concepts::vm_ir::search::MultiNeedleMatch;
use crate::direct_match::schema::internal::{CiLiteralChunk, RegexScreenEntry, ScreenId};
use crate::direct_match::schema::{BitWord, SourceBytes};
use ryo_language::Flag;
use std::cmp::Ordering;
use std::str;

/// Whether a source buffer is purely ASCII or contains at least one non-ASCII byte.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SourceAsciiClass {
    /// Every byte in the source buffer is `< 0x80`.
    AsciiOnly,
    /// At least one byte in the source buffer is `>= 0x80`.
    HasNonAscii,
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

/// Test whether `src` contains any non-ASCII byte (`>= 0x80`) using 8-byte SWAR loads.
pub(super) fn has_non_ascii_bytes(src: SourceBytes<'_>) -> Flag {
    let (chunks, rem) = src.0.as_chunks::<8>();
    for &chunk in chunks {
        let word = u64::from_le_bytes(chunk);
        if (word & 0x8080_8080_8080_8080) != 0 {
            return Flag::Raised;
        }
    }
    if rem.iter().any(|&byte| byte >= 0x80) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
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

/// Carry-free 8-byte SWAR zero-byte lane detector returning `0x80` in every zero lane and `0x00` elsewhere.
#[inline]
const fn swar_zero_lanes(word: u64) -> u64 {
    let low7 = word & 0x7F7F_7F7F_7F7F_7F7F;
    !((low7 + 0x7F7F_7F7F_7F7F_7F7F) | word | 0x7F7F_7F7F_7F7F_7F7F)
}

/// Compute the 32-bit rare control-byte bitmask for all lanes flagged in `rare_lanes` within `chunk`.
#[inline]
fn rare_ctrl_mask_for_chunk(chunk: [u8; 8], mut rare_lanes: u64) -> u32 {
    let mut mask = 0_u32;
    while rare_lanes != 0 {
        let Ok(bit) = usize::try_from(rare_lanes.trailing_zeros()) else {
            break;
        };
        let lane = bit >> 3_u32;
        rare_lanes &= !(0x80_u64 << (lane << 3_u32));
        if let Some(&byte) = chunk.get(lane)
            && byte < 32
        {
            mask |= 1_u32 << byte;
        }
    }
    mask
}

/// Single-pass 8-byte SWAR scan returning `(rare_ctrl_mask, has_non_ascii)` for `src`.
///
/// `rare_ctrl_mask` has bit `b` set iff byte `b` (`0x00..0x20`, excluding `\t`, `\n`, `\r`)
/// occurs anywhere in `src`. `has_non_ascii` is `Flag::Raised` iff any byte `>= 0x80` occurs.
pub(super) fn scan_rare_ctrl_and_non_ascii(src: SourceBytes<'_>) -> (u32, Flag) {
    let mut ctrl_mask = 0_u32;
    let mut saw_non_ascii = 0_u64;
    let (chunks, rem) = src.0.as_chunks::<8>();
    for &chunk in chunks {
        let word = u64::from_le_bytes(chunk);
        saw_non_ascii |= word & 0x8080_8080_8080_8080;
        let lt20 = swar_zero_lanes(word & 0xE0E0_E0E0_E0E0_E0E0);
        if lt20 != 0 {
            let is_common = swar_zero_lanes(word ^ 0x0A0A_0A0A_0A0A_0A0A)
                | swar_zero_lanes(word ^ 0x0909_0909_0909_0909)
                | swar_zero_lanes(word ^ 0x0D0D_0D0D_0D0D_0D0D);
            let rare_lanes = lt20 & !is_common;
            if rare_lanes != 0 {
                ctrl_mask |= rare_ctrl_mask_for_chunk(chunk, rare_lanes);
            }
        }
    }
    for &byte in rem {
        if byte >= 0x80 {
            saw_non_ascii = 1;
        } else if byte < 32 && !matches!(byte, b'\t' | b'\n' | b'\r') {
            ctrl_mask |= 1_u32 << byte;
        } else {
            // Printable ASCII or common whitespace byte.
        }
    }
    let non_ascii = if saw_non_ascii != 0 {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    (ctrl_mask, non_ascii)
}

/// Inspect only the non-ASCII lanes of an 8-byte SWAR chunk for sorted Unicode range matches.
#[inline]
fn chunk_has_unicode_lead(
    src: SourceBytes<'_>,
    base: usize,
    mut high_bits: u64,
    entry: &RegexScreenEntry,
) -> Flag {
    let RegexScreenEntry::CharClass {
        unicode_lead_mask,
        unicode_ranges,
        ..
    } = entry
    else {
        return Flag::Lowered;
    };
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

/// Evaluate a `RegexScreenEntry::CharClass` against `src` using cached control-byte mask + SWAR Unicode scan.
fn char_class_matches(
    entry: &RegexScreenEntry,
    src: SourceBytes<'_>,
    rare_ctrl_mask: u32,
    ascii_class: SourceAsciiClass,
) -> Flag {
    let RegexScreenEntry::CharClass {
        control_mask,
        unicode_ranges,
        ..
    } = entry
    else {
        return Flag::Lowered;
    };
    if (rare_ctrl_mask & *control_mask) != 0 {
        return Flag::Raised;
    }
    if unicode_ranges.is_empty() || ascii_class != SourceAsciiClass::HasNonAscii {
        return Flag::Lowered;
    }
    let (chunks, rem) = src.0.as_chunks::<8>();
    for (chunk_idx, &chunk) in chunks.iter().enumerate() {
        let word = u64::from_le_bytes(chunk);
        let high_bits = word & 0x8080_8080_8080_8080;
        if high_bits != 0
            && chunk_has_unicode_lead(src, chunk_idx * 8, high_bits, entry) == Flag::Raised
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
        && chunk_has_unicode_lead(src, rem_base, rem_high_bits, entry) == Flag::Raised
    {
        return Flag::Raised;
    }
    Flag::Lowered
}

/// Compute the maximum byte length of any newline-delimited line in `src` in a single `memchr` pass.
pub(super) fn max_line_len(src: SourceBytes<'_>) -> usize {
    let mut max_len = 0_usize;
    let mut start = 0_usize;
    for pos in memchr::memchr_iter(b'\n', src.0) {
        let len = pos - start;
        if len > max_len {
            max_len = len;
        }
        start = pos + 1;
    }
    let tail = src.0.len() - start;
    max_len.max(tail)
}

/// Evaluate a non-CI regex screen entry against `src`.
pub(super) fn regex_screen_matches(
    entry: &RegexScreenEntry,
    src: SourceBytes<'_>,
    rare_ctrl_mask: u32,
    ascii_class: SourceAsciiClass,
) -> Flag {
    let matched = match entry {
        RegexScreenEntry::General(regex) => regex.is_match(src.0) == Flag::Raised,
        RegexScreenEntry::Unused
        | RegexScreenEntry::CiAscii(_)
        | RegexScreenEntry::CiAsciiEscape(_)
        | RegexScreenEntry::MinLineLen(_) => false,
        RegexScreenEntry::AnyByte { bytes, len } => match *len {
            1 => bytes
                .first()
                .is_some_and(|&b0| memchr::memchr(b0, src.0).is_some()),
            2 => bytes
                .first()
                .zip(bytes.get(1))
                .is_some_and(|(&b0, &b1)| memchr::memchr2(b0, b1, src.0).is_some()),
            3 => bytes
                .first()
                .zip(bytes.get(1))
                .zip(bytes.get(2))
                .is_some_and(|((&b0, &b1), &b2)| memchr::memchr3(b0, b1, b2, src.0).is_some()),
            _ => false,
        },
        RegexScreenEntry::CharClass { .. } => {
            return char_class_matches(entry, src, rare_ctrl_mask, ascii_class);
        }
        RegexScreenEntry::NonPrintable {
            control_mask,
            needs_non_ascii,
            regex,
            ..
        } => {
            let may_hit = (*needs_non_ascii == Flag::Raised
                && ascii_class == SourceAsciiClass::HasNonAscii)
                || (rare_ctrl_mask & *control_mask) != 0;
            may_hit && regex.is_match(src.0) == Flag::Raised
        }
    };
    if matched { Flag::Raised } else { Flag::Lowered }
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
