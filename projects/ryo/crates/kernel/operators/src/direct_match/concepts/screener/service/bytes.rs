//! SWAR byte, char-class, Aho-Corasick chunk, and regex-screen matchers for `ScreenerService`.

use crate::direct_match::concepts::vm_ir::schema::CompiledRegex;
use crate::direct_match::concepts::vm_ir::search::MultiNeedleMatch;
use crate::direct_match::schema::internal::{
    CiLiteralChunk, LiteralChunk, RegexScreenEntry, ScreenId,
};
use crate::direct_match::schema::{BitWord, ByteVal, SourceBytes};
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

/// Scan one case-sensitive literal chunk using mandatory SIMD Teddy `find_first` + bounded O(N) overlapping tail scan.
#[inline]
pub(super) fn scan_literal_chunk(
    chunk: &LiteralChunk,
    src: SourceBytes<'_>,
    present_bits: &mut [BitWord],
) {
    let MultiNeedleMatch::Found { pattern, resume_at } = chunk.ac.find_first(src.0) else {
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

/// Test whether any byte lane in an 8-byte SWAR `word` equals `byte`.
#[inline]
const fn swar_has_byte(word: BitWord, byte: ByteVal) -> Flag {
    let diff = word.0 ^ u64::from_le_bytes([byte.0; 8]);
    if (diff.wrapping_sub(0x0101_0101_0101_0101) & !diff & 0x8080_8080_8080_8080) != 0 {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Test whether any byte in `control_bytes` appears in `src`.
#[inline]
fn any_control_byte(control_bytes: &[u8], src: SourceBytes<'_>) -> Flag {
    let hit = match control_bytes {
        [] => false,
        [b0] => memchr::memchr(*b0, src.0).is_some(),
        [b0, b1] => memchr::memchr2(*b0, *b1, src.0).is_some(),
        [b0, b1, b2] => memchr::memchr3(*b0, *b1, *b2, src.0).is_some(),
        bytes => bytes
            .iter()
            .any(|&byte| memchr::memchr(byte, src.0).is_some()),
    };
    if hit { Flag::Raised } else { Flag::Lowered }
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

/// Evaluate a `RegexScreenEntry::CharClass` against `src` using SWAR for 8-byte blocks.
fn char_class_matches(
    entry: &RegexScreenEntry,
    src: SourceBytes<'_>,
    ascii_class: SourceAsciiClass,
) -> Flag {
    let RegexScreenEntry::CharClass {
        control_bytes,
        unicode_ranges,
        ..
    } = entry
    else {
        return Flag::Lowered;
    };
    let check_uni = !unicode_ranges.is_empty() && ascii_class == SourceAsciiClass::HasNonAscii;
    if !check_uni {
        return any_control_byte(control_bytes, src);
    }
    let (c0, c1, use_swar_ctrl) = match control_bytes.as_ref() {
        [] => (0_u8, 0_u8, false),
        [b0] => (*b0, *b0, true),
        [b0, b1] => (*b0, *b1, true),
        _ => {
            if any_control_byte(control_bytes, src) == Flag::Raised {
                return Flag::Raised;
            }
            (0_u8, 0_u8, false)
        }
    };
    let (chunks, rem) = src.0.as_chunks::<8>();
    for (chunk_idx, &chunk) in chunks.iter().enumerate() {
        let word = BitWord(u64::from_le_bytes(chunk));
        if use_swar_ctrl
            && (swar_has_byte(word, ByteVal(c0)) == Flag::Raised
                || (c1 != c0 && swar_has_byte(word, ByteVal(c1)) == Flag::Raised))
        {
            return Flag::Raised;
        }
        let high_bits = word.0 & 0x8080_8080_8080_8080;
        if high_bits != 0
            && chunk_has_unicode_lead(src, chunk_idx * 8, high_bits, entry) == Flag::Raised
        {
            return Flag::Raised;
        }
    }
    let rem_base = chunks.len() * 8;
    let mut rem_high_bits = 0_u64;
    for (rem_idx, &byte) in rem.iter().enumerate() {
        if use_swar_ctrl && (byte == c0 || byte == c1) {
            return Flag::Raised;
        }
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

/// Test whether `src` contains any line whose byte length is at least `min_len`.
fn has_line_at_least(src: SourceBytes<'_>, min_len: usize) -> Flag {
    let mut start = 0_usize;
    for pos in memchr::memchr_iter(b'\n', src.0) {
        if pos - start >= min_len {
            return Flag::Raised;
        }
        start = pos + 1;
    }
    if src.0.len() - start >= min_len {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Evaluate a non-CI regex screen entry against `src`.
pub(super) fn regex_screen_matches(
    entry: &RegexScreenEntry,
    src: SourceBytes<'_>,
    ascii_class: SourceAsciiClass,
) -> Flag {
    let matched = match entry {
        RegexScreenEntry::General(regex) => regex.is_match(src.0) == Flag::Raised,
        RegexScreenEntry::Unused
        | RegexScreenEntry::CiAscii(_)
        | RegexScreenEntry::CiAsciiEscape(_) => false,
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
        RegexScreenEntry::MinLineLen(min_len) => {
            return has_line_at_least(src, min_len.0);
        }
        RegexScreenEntry::CharClass { .. } => {
            return char_class_matches(entry, src, ascii_class);
        }
        RegexScreenEntry::NonPrintable {
            control_bytes,
            needs_non_ascii,
            regex,
        } => {
            let may_hit = (*needs_non_ascii == Flag::Raised
                && ascii_class == SourceAsciiClass::HasNonAscii)
                || any_control_byte(control_bytes, src) == Flag::Raised;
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
