//! Precheck token regex evaluation and SWAR Unicode character-class scanning helpers.

use super::super::types::{
    AsciiMaskPair, ByteNeedle, PrecheckTokenCtx, ScreenByteOffset, SwarWord,
};
use crate::direct_match::concepts::screen_ir::schema::RegexScreenEntry;
use crate::direct_match::concepts::vm_ir::schema::{CompiledRegex, SourceBytes};
use ryo_language::Flag;
use std::cmp::Ordering;
use std::str;

/// Bit mask setting bit 7 (`0x80`) in every lane of a 64-bit SWAR word.
const SWAR_HIGH_BITS: u64 = 0x8080_8080_8080_8080;
/// ASCII upper exclusive bound (`128`).
const ASCII_LIMIT: u8 = 0x80;
/// Bit shift converting an ASCII byte into its 64-bit word index.
const BYTE_WORD_SHIFT: u8 = 6;
/// Bit mask extracting a byte's bit position inside a 64-bit word.
const BYTE_WORD_MASK: u8 = 63;
/// Shift converting bit index into byte lane inside a 64-bit SWAR word.
const LANE_BIT_SHIFT: u32 = 3;
/// Width of one 8-byte SWAR chunk.
const SWAR_CHUNK_BYTES: usize = 8;

impl PrecheckTokenCtx<'_> {
    /// Evaluate a compiled token regex against `self.tbytes`.
    pub(super) fn compiled_regex_matches(&self, regex: &CompiledRegex) -> Flag {
        let hay = self.tbytes;
        let matched = match regex {
            CompiledRegex::StartsWith(prefix) => hay.0.starts_with(prefix),
            CompiledRegex::EndsWith(suffix) => hay.0.ends_with(suffix),
            CompiledRegex::ExactOneOf(set) => set.iter().any(|word| word.as_ref() == hay.0),
            CompiledRegex::SingleByteClass(mask) => {
                hay.0.len() == 1
                    && hay.0.first().is_some_and(|&byte| {
                        AsciiMaskPair(*mask).contains_byte(ByteNeedle(byte)) == Flag::Raised
                    })
            }
            CompiledRegex::PrefixAsciiClass(detail) => {
                hay.0.starts_with(&detail.prefix)
                    && hay.0.len() >= detail.prefix.len() + usize::from(detail.min_rep)
                    && hay.0.get(detail.prefix.len()..).is_some_and(|tail| {
                        tail.iter().all(|&byte| {
                            AsciiMaskPair(detail.class).contains_byte(ByteNeedle(byte))
                                == Flag::Raised
                        })
                    })
            }
            CompiledRegex::AnyAsciiOrWords(detail) => {
                hay.0.iter().any(|&byte| {
                    AsciiMaskPair(detail.mask).contains_byte(ByteNeedle(byte)) == Flag::Raised
                }) || detail
                    .words
                    .iter()
                    .any(|word| memchr::memmem::find(hay.0, word).is_some())
            }
            CompiledRegex::StartsWithOneOf(detail) => {
                if hay.0.len() < detail.min_len {
                    false
                } else if detail.has_first_byte == Flag::Raised
                    && let Some(&byte) = hay.0.first()
                    && AsciiMaskPair(detail.first_byte).contains_byte(ByteNeedle(byte))
                        == Flag::Lowered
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
                    && AsciiMaskPair(detail.first_byte).contains_byte(ByteNeedle(byte))
                        == Flag::Lowered
                {
                    false
                } else {
                    detail.regex.0.is_match(hay.0)
                }
            }
        };
        if matched { Flag::Raised } else { Flag::Lowered }
    }
}

/// Inspect only the non-ASCII lanes of an 8-byte SWAR chunk for sorted Unicode range matches.
#[inline]
fn chunk_has_unicode_lead(
    src: SourceBytes<'_>,
    base: ScreenByteOffset,
    high_bits: SwarWord,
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
    let mut rem = high_bits.0;
    while rem != 0 {
        let Ok(bit) = usize::try_from(rem.trailing_zeros()) else {
            break;
        };
        let lane = bit >> LANE_BIT_SHIFT;
        rem &= !(0x80_u64 << (lane << LANE_BIT_SHIFT));
        let Some(tail) = src.0.get(base.0 + lane..) else {
            continue;
        };
        let Some(&byte) = tail.first() else {
            continue;
        };
        if byte < ASCII_LIMIT {
            continue;
        }
        let idx = byte - ASCII_LIMIT;
        if unicode_lead_mask
            .get(usize::from(idx >> BYTE_WORD_SHIFT))
            .is_none_or(|&word| (word & (1_u64 << (idx & BYTE_WORD_MASK))) == 0)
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
pub(super) fn scan_unicode_char_class(src: SourceBytes<'_>, entry: &RegexScreenEntry) -> Flag {
    let RegexScreenEntry::CharClass { unicode_ranges, .. } = entry else {
        return Flag::Lowered;
    };
    if unicode_ranges.is_empty() {
        return Flag::Lowered;
    }
    let (chunks, rem) = src.0.as_chunks::<SWAR_CHUNK_BYTES>();
    for (chunk_idx, &chunk) in chunks.iter().enumerate() {
        let word = u64::from_le_bytes(chunk);
        let high_bits = word & SWAR_HIGH_BITS;
        if high_bits != 0
            && chunk_has_unicode_lead(
                src,
                ScreenByteOffset(chunk_idx * SWAR_CHUNK_BYTES),
                SwarWord(high_bits),
                entry,
            ) == Flag::Raised
        {
            return Flag::Raised;
        }
    }
    let rem_base = chunks.len() * SWAR_CHUNK_BYTES;
    let mut rem_high_bits = 0_u64;
    for (rem_idx, &byte) in rem.iter().enumerate() {
        if byte >= ASCII_LIMIT {
            rem_high_bits |= 0x80_u64 << (rem_idx << LANE_BIT_SHIFT);
        }
    }
    if rem_high_bits != 0
        && chunk_has_unicode_lead(
            src,
            ScreenByteOffset(rem_base),
            SwarWord(rem_high_bits),
            entry,
        ) == Flag::Raised
    {
        return Flag::Raised;
    }
    Flag::Lowered
}
