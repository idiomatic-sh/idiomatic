//! Raw-byte regex synthesis helpers for fused dispatch discriminators.

use super::super::types::ChosenNeedles;
use crate::direct_match::concepts::compiler_screening::constants::{
    RE_ALT_ANCHOR_END_CLOSE, RE_ANCHOR_END_CLOSE, RE_BYTES_ANCHOR_ALT_OPEN,
    RE_BYTES_ANCHOR_OPT_EMPTY, RE_BYTES_ANCHOR_START, RE_BYTES_GROUP_OPEN, RE_DOUBLE_CLOSE,
    RE_HEX_PREFIX, RE_MIN_QUANT_END_CLOSE, RE_NON_ASCII_CLASS, RE_NON_ASCII_TAIL,
    RE_NON_LATIN1_CLASS,
};
use crate::direct_match::concepts::compiler_screening::types::{
    ClauseDiscriminator, SynthesizedPattern,
};
use crate::direct_match::concepts::compiler_shape::types::{
    CompilerByte, CompilerBytes, CompilerChar, CompilerStr, CompilerString, FirstByteMask,
    KindCodeKey, WordSlice,
};
use crate::direct_match::concepts::vm_ir::schema::{CompiledNeedle, CompiledRegex, RequiredNeedle};

/// Maximum exact-word set size routed to the O(1) `ExactClauseMap` hash table.
const MAX_EXACT_WORDS: usize = 64;

/// Converts a 4-bit nibble (`0..=15`) to its lowercase ASCII hexadecimal digit.
const fn hex_nibble(nibble: CompilerByte) -> CompilerChar {
    CompilerChar(match nibble.0 & 0x0f_u8 {
        0 => '0',
        1 => '1',
        2 => '2',
        3 => '3',
        4 => '4',
        5 => '5',
        6 => '6',
        7 => '7',
        8 => '8',
        9 => '9',
        10 => 'a',
        11 => 'b',
        12 => 'c',
        13 => 'd',
        14 => 'e',
        _ => 'f',
    })
}

/// Appends `\xHH` for `byte` onto `buf` without fallible formatting.
fn append_hex_escape(mut buf: CompilerString, byte: CompilerByte) -> CompilerString {
    buf.0.push_str(RE_HEX_PREFIX);
    buf.0.push(hex_nibble(CompilerByte(byte.0 >> 4_u8)).0);
    buf.0.push(hex_nibble(byte).0);
    buf
}

/// Escapes an arbitrary byte slice into a raw-byte `(?-u:...)` regex literal appended onto `buf`.
fn append_escaped_bytes(mut buf: CompilerString, bytes: CompilerBytes<'_>) -> CompilerString {
    for &byte in bytes.0 {
        if byte.is_ascii_alphanumeric() || byte == b'_' {
            buf.0.push(char::from(byte));
        } else {
            buf.0.push_str(RE_HEX_PREFIX);
            buf.0.push(hex_nibble(CompilerByte(byte >> 4_u8)).0);
            buf.0.push(hex_nibble(CompilerByte(byte)).0);
        }
    }
    buf
}

/// Appends a raw-byte character class `[...]` for all set bits in `mask` onto `buf`.
fn append_ascii_class(mut buf: CompilerString, mask: FirstByteMask) -> CompilerString {
    if mask.0 == [0, 0] {
        buf.0.push_str(RE_NON_LATIN1_CLASS);
        return buf;
    }
    buf.0.push('[');
    let mut in_range = false;
    let mut start = 0_u8;
    for byte in 0_u8..=128_u8 {
        let set = byte < 128 && {
            let word = if byte < 64 { mask.0[0] } else { mask.0[1] };
            (word & (1_u64 << (byte & 63_u8))) != 0
        };
        if set && !in_range {
            start = byte;
            in_range = true;
        } else if !set && in_range {
            let end = byte.saturating_sub(1);
            buf.0.push_str(RE_HEX_PREFIX);
            buf.0.push(hex_nibble(CompilerByte(start >> 4_u8)).0);
            buf.0.push(hex_nibble(CompilerByte(start)).0);
            if start != end {
                buf.0.push('-');
                buf.0.push_str(RE_HEX_PREFIX);
                buf.0.push(hex_nibble(CompilerByte(end >> 4_u8)).0);
                buf.0.push(hex_nibble(CompilerByte(end)).0);
            }
            in_range = false;
        } else {
            // Continuation of set or unset run.
        }
    }
    buf.0.push(']');
    buf
}

/// Appends a 128-bit ASCII first-byte class together with `\x80-\xff` non-ASCII lead bytes onto `buf`.
fn append_first_byte_class(mut buf: CompilerString, mask: FirstByteMask) -> CompilerString {
    buf.0.push('[');
    let mut in_range = false;
    let mut start = 0_u8;
    for byte in 0_u8..=128_u8 {
        let set = byte < 128 && {
            let word = if byte < 64 { mask.0[0] } else { mask.0[1] };
            (word & (1_u64 << (byte & 63_u8))) != 0
        };
        if set && !in_range {
            start = byte;
            in_range = true;
        } else if !set && in_range {
            let end = byte.saturating_sub(1);
            buf.0.push_str(RE_HEX_PREFIX);
            buf.0.push(hex_nibble(CompilerByte(start >> 4_u8)).0);
            buf.0.push(hex_nibble(CompilerByte(start)).0);
            if start != end {
                buf.0.push('-');
                buf.0.push_str(RE_HEX_PREFIX);
                buf.0.push(hex_nibble(CompilerByte(end >> 4_u8)).0);
                buf.0.push(hex_nibble(CompilerByte(end)).0);
            }
            in_range = false;
        } else {
            // Continuation of set or unset run.
        }
    }
    buf.0.push_str(RE_NON_ASCII_TAIL);
    buf
}

/// Synthesizes an anchored raw-byte prefix regex `(?-u:\A<prefix>)`.
pub(super) fn format_prefix_pattern(prefix: CompilerBytes<'_>) -> CompilerString {
    let mut buf = append_escaped_bytes(CompilerString(String::from(RE_BYTES_ANCHOR_START)), prefix);
    buf.0.push(')');
    buf
}

/// Synthesizes a raw-byte first-byte class regex respecting whether empty inputs can match.
pub(super) fn format_first_byte_pattern(
    mask: FirstByteMask,
    min_len: KindCodeKey,
) -> CompilerString {
    let mut buf = CompilerString(String::with_capacity(64));
    if min_len.0 > 0 {
        buf.0.push_str(RE_BYTES_ANCHOR_START);
        buf = append_first_byte_class(buf, mask);
        buf.0.push(')');
    } else {
        buf.0.push_str(RE_BYTES_ANCHOR_OPT_EMPTY);
        buf = append_first_byte_class(buf, mask);
        buf.0.push_str(RE_DOUBLE_CLOSE);
    }
    buf
}

/// Synthesizes a raw-byte regex equivalent to `CompiledRegex`.
pub(super) fn compiled_regex_to_pattern(regex: &CompiledRegex) -> ClauseDiscriminator<'_> {
    match regex {
        CompiledRegex::Full(full) => {
            ClauseDiscriminator::BorrowedRegex(CompilerStr(full.regex.0.as_str()))
        }
        CompiledRegex::StartsWith(prefix) => {
            let mut buf = append_escaped_bytes(
                CompilerString(String::from(RE_BYTES_ANCHOR_START)),
                CompilerBytes(prefix),
            );
            buf.0.push(')');
            ClauseDiscriminator::OwnedRegex(buf)
        }
        CompiledRegex::EndsWith(suffix) => {
            let mut buf = append_escaped_bytes(
                CompilerString(String::from(RE_BYTES_GROUP_OPEN)),
                CompilerBytes(suffix),
            );
            buf.0.push_str(RE_ANCHOR_END_CLOSE);
            ClauseDiscriminator::OwnedRegex(buf)
        }
        CompiledRegex::ExactOneOf(set) => {
            if !set.is_empty() && set.len() <= MAX_EXACT_WORDS {
                return ClauseDiscriminator::Exact(WordSlice(set));
            }
            let mut buf = CompilerString(String::from(RE_BYTES_ANCHOR_ALT_OPEN));
            for (idx, word) in set.iter().enumerate() {
                if idx > 0 {
                    buf.0.push('|');
                }
                buf = append_escaped_bytes(buf, CompilerBytes(word));
            }
            buf.0.push_str(RE_ALT_ANCHOR_END_CLOSE);
            ClauseDiscriminator::OwnedRegex(buf)
        }
        CompiledRegex::SingleByteClass(mask) => {
            let mut buf = CompilerString(String::with_capacity(48));
            buf.0.push_str(RE_BYTES_ANCHOR_START);
            buf = append_ascii_class(buf, FirstByteMask(*mask));
            buf.0.push_str(RE_ANCHOR_END_CLOSE);
            ClauseDiscriminator::OwnedRegex(buf)
        }
        CompiledRegex::PrefixAsciiClass(data) => {
            let mut buf = append_escaped_bytes(
                CompilerString(String::from(RE_BYTES_ANCHOR_START)),
                CompilerBytes(&data.prefix),
            );
            buf = append_ascii_class(buf, FirstByteMask(data.class));
            buf.0.push('{');
            buf.0.push_str(&data.min_rep.to_string());
            buf.0.push_str(RE_MIN_QUANT_END_CLOSE);
            ClauseDiscriminator::OwnedRegex(buf)
        }
        CompiledRegex::AnyAsciiOrWords(data) => {
            let mut buf = CompilerString(String::from(RE_BYTES_GROUP_OPEN));
            let mut has_alt = false;
            if data.mask != [0, 0] {
                buf = append_ascii_class(buf, FirstByteMask(data.mask));
                has_alt = true;
            }
            for word in &data.words {
                if has_alt {
                    buf.0.push('|');
                }
                buf = append_escaped_bytes(buf, CompilerBytes(word));
                has_alt = true;
            }
            if !has_alt {
                buf.0.push_str(RE_NON_LATIN1_CLASS);
            }
            buf.0.push(')');
            ClauseDiscriminator::OwnedRegex(buf)
        }
        CompiledRegex::StartsWithOneOf(data) => {
            let mut buf = CompilerString(String::from(RE_BYTES_ANCHOR_ALT_OPEN));
            for (idx, prefix) in data.prefixes.iter().enumerate() {
                if idx > 0 {
                    buf.0.push('|');
                }
                buf = append_escaped_bytes(buf, CompilerBytes(prefix));
            }
            buf.0.push_str(RE_DOUBLE_CLOSE);
            ClauseDiscriminator::OwnedRegex(buf)
        }
    }
}

/// Synthesizes a raw-byte regex from the first non-empty, empty-free required needle group.
pub(super) fn first_needle_group_regex(needles: &[RequiredNeedle]) -> SynthesizedPattern {
    let mut group_idx = 0_usize;
    let mut alt_idx = 0_usize;
    let mut chosen = ChosenNeedles::Absent;
    while let Some(RequiredNeedle::AnyOf(alts)) = needles.get(group_idx) {
        if alts.is_empty() {
            group_idx += 1;
            alt_idx = 0;
            continue;
        }
        match alts.get(alt_idx) {
            Some(CompiledNeedle::Empty) => {
                group_idx += 1;
                alt_idx = 0;
            }
            Some(_) => {
                alt_idx += 1;
            }
            None => {
                chosen = ChosenNeedles::Chosen(alts);
                break;
            }
        }
    }
    let ChosenNeedles::Chosen(alts) = chosen else {
        return SynthesizedPattern::Absent;
    };
    let mut buf = CompilerString(String::from(RE_BYTES_GROUP_OPEN));
    for (idx, alt) in alts.iter().enumerate() {
        if idx > 0 {
            buf.0.push('|');
        }
        match alt {
            CompiledNeedle::Empty => {}
            CompiledNeedle::Byte(byte) => buf = append_hex_escape(buf, CompilerByte(*byte)),
            CompiledNeedle::NonAscii => buf.0.push_str(RE_NON_ASCII_CLASS),
            CompiledNeedle::Finder(bytes, _) => {
                buf = append_escaped_bytes(buf, CompilerBytes(bytes))
            }
        }
    }
    buf.0.push(')');
    SynthesizedPattern::Pattern(buf)
}
