//! Raw-byte regex synthesis helpers for fused dispatch discriminators.

use super::{ClauseDiscriminator, MAX_EXACT_WORDS};
use crate::direct_match::concepts::vm_ir::schema::{CompiledNeedle, CompiledRegex, RequiredNeedle};

/// Converts a 4-bit nibble (`0..=15`) to its lowercase ASCII hexadecimal digit.
const fn hex_nibble(nibble: u8) -> char {
    match nibble & 0x0f_u8 {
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
    }
}

/// Owned raw-byte regex pattern builder with non-fallible escaping methods.
struct RegexBuf(String);

impl RegexBuf {
    /// Creates a regex buffer initialized with `prefix`.
    fn with_prefix(prefix: &str) -> Self {
        Self(String::from(prefix))
    }

    /// Creates a regex buffer with `capacity` bytes preallocated.
    fn with_capacity(capacity: usize) -> Self {
        Self(String::with_capacity(capacity))
    }

    /// Appends `\xHH` for `byte` without fallible formatting.
    fn push_hex_escape(&mut self, byte: u8) {
        self.0.push_str("\\x");
        self.0.push(hex_nibble(byte >> 4_u8));
        self.0.push(hex_nibble(byte));
    }

    /// Escapes an arbitrary byte slice into a raw-byte `(?-u:...)` regex literal.
    fn push_escaped_bytes(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            if byte.is_ascii_alphanumeric() || byte == b'_' {
                self.0.push(char::from(byte));
            } else {
                self.0.push_str("\\x");
                self.0.push(hex_nibble(byte >> 4_u8));
                self.0.push(hex_nibble(byte));
            }
        }
    }

    /// Appends a raw-byte character class `[...]` for all set bits in `mask`.
    fn push_ascii_class(&mut self, mask: [u64; 2]) {
        if mask == [0, 0] {
            self.0.push_str("[^\\x00-\\xff]");
            return;
        }
        self.0.push('[');
        let mut in_range = false;
        let mut start = 0_u8;
        for byte in 0_u8..=128_u8 {
            let set = byte < 128 && {
                let word = if byte < 64 { mask[0] } else { mask[1] };
                (word & (1_u64 << (byte & 63_u8))) != 0
            };
            if set && !in_range {
                start = byte;
                in_range = true;
            } else if !set && in_range {
                let end = byte.saturating_sub(1);
                self.0.push_str("\\x");
                self.0.push(hex_nibble(start >> 4_u8));
                self.0.push(hex_nibble(start));
                if start != end {
                    self.0.push('-');
                    self.0.push_str("\\x");
                    self.0.push(hex_nibble(end >> 4_u8));
                    self.0.push(hex_nibble(end));
                }
                in_range = false;
            } else {
                // Continuation of set or unset run.
            }
        }
        self.0.push(']');
    }

    /// Appends a 128-bit ASCII first-byte class together with `\x80-\xff` non-ASCII lead bytes.
    fn push_first_byte_class(&mut self, mask: [u64; 2]) {
        self.0.push('[');
        let mut in_range = false;
        let mut start = 0_u8;
        for byte in 0_u8..=128_u8 {
            let set = byte < 128 && {
                let word = if byte < 64 { mask[0] } else { mask[1] };
                (word & (1_u64 << (byte & 63_u8))) != 0
            };
            if set && !in_range {
                start = byte;
                in_range = true;
            } else if !set && in_range {
                let end = byte.saturating_sub(1);
                self.0.push_str("\\x");
                self.0.push(hex_nibble(start >> 4_u8));
                self.0.push(hex_nibble(start));
                if start != end {
                    self.0.push('-');
                    self.0.push_str("\\x");
                    self.0.push(hex_nibble(end >> 4_u8));
                    self.0.push(hex_nibble(end));
                }
                in_range = false;
            } else {
                // Continuation of set or unset run.
            }
        }
        self.0.push_str("\\x80-\\xff]");
    }
}

/// Synthesizes an anchored raw-byte prefix regex `(?-u:\A<prefix>)`.
pub(super) fn format_prefix_pattern(prefix: &[u8]) -> String {
    let mut buf = RegexBuf::with_prefix("(?-u:\\A");
    buf.push_escaped_bytes(prefix);
    buf.0.push(')');
    buf.0
}

/// Synthesizes a raw-byte first-byte class regex respecting whether empty inputs can match.
pub(super) fn format_first_byte_pattern(mask: [u64; 2], min_len: u16) -> String {
    let mut buf = RegexBuf::with_capacity(64);
    if min_len > 0 {
        buf.0.push_str("(?-u:\\A");
        buf.push_first_byte_class(mask);
        buf.0.push(')');
    } else {
        buf.0.push_str("(?-u:\\A(?:\\z|");
        buf.push_first_byte_class(mask);
        buf.0.push_str("))");
    }
    buf.0
}

/// Synthesizes a raw-byte regex equivalent to `CompiledRegex`.
pub(super) fn compiled_regex_to_pattern(regex: &CompiledRegex) -> ClauseDiscriminator<'_> {
    match regex {
        CompiledRegex::Full(full) => ClauseDiscriminator::BorrowedRegex(full.regex.as_str()),
        CompiledRegex::StartsWith(prefix) => {
            let mut buf = RegexBuf::with_prefix("(?-u:\\A");
            buf.push_escaped_bytes(prefix);
            buf.0.push(')');
            ClauseDiscriminator::OwnedRegex(buf.0)
        }
        CompiledRegex::EndsWith(suffix) => {
            let mut buf = RegexBuf::with_prefix("(?-u:");
            buf.push_escaped_bytes(suffix);
            buf.0.push_str("\\z)");
            ClauseDiscriminator::OwnedRegex(buf.0)
        }
        CompiledRegex::ExactOneOf(set) => {
            if !set.is_empty() && set.len() <= MAX_EXACT_WORDS {
                return ClauseDiscriminator::Exact(set);
            }
            let mut buf = RegexBuf::with_prefix("(?-u:\\A(?:");
            for (idx, word) in set.iter().enumerate() {
                if idx > 0 {
                    buf.0.push('|');
                }
                buf.push_escaped_bytes(word);
            }
            buf.0.push_str(")\\z)");
            ClauseDiscriminator::OwnedRegex(buf.0)
        }
        CompiledRegex::SingleByteClass(mask) => {
            let mut buf = RegexBuf::with_capacity(48);
            buf.0.push_str("(?-u:\\A");
            buf.push_ascii_class(*mask);
            buf.0.push_str("\\z)");
            ClauseDiscriminator::OwnedRegex(buf.0)
        }
        CompiledRegex::PrefixAsciiClass(data) => {
            let mut buf = RegexBuf::with_prefix("(?-u:\\A");
            buf.push_escaped_bytes(&data.prefix);
            buf.push_ascii_class(data.class);
            buf.0.push('{');
            buf.0.push_str(&data.min_rep.to_string());
            buf.0.push_str(",}\\z)");
            ClauseDiscriminator::OwnedRegex(buf.0)
        }
        CompiledRegex::AnyAsciiOrWords(data) => {
            let mut buf = RegexBuf::with_prefix("(?-u:");
            let mut has_alt = false;
            if data.mask != [0, 0] {
                buf.push_ascii_class(data.mask);
                has_alt = true;
            }
            for word in &data.words {
                if has_alt {
                    buf.0.push('|');
                }
                buf.push_escaped_bytes(word);
                has_alt = true;
            }
            if !has_alt {
                buf.0.push_str("[^\\x00-\\xff]");
            }
            buf.0.push(')');
            ClauseDiscriminator::OwnedRegex(buf.0)
        }
        CompiledRegex::StartsWithOneOf(data) => {
            let mut buf = RegexBuf::with_prefix("(?-u:\\A(?:");
            for (idx, prefix) in data.prefixes.iter().enumerate() {
                if idx > 0 {
                    buf.0.push('|');
                }
                buf.push_escaped_bytes(prefix);
            }
            buf.0.push_str("))");
            ClauseDiscriminator::OwnedRegex(buf.0)
        }
    }
}

/// Synthesizes a raw-byte regex from the first non-empty, empty-free required needle group.
pub(super) fn first_needle_group_regex(needles: &[RequiredNeedle]) -> Option<String> {
    let mut group_idx = 0_usize;
    let mut alt_idx = 0_usize;
    let mut chosen: Option<&[CompiledNeedle]> = None;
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
                chosen = Some(alts);
                break;
            }
        }
    }
    let alts = chosen?;
    let mut buf = RegexBuf::with_prefix("(?-u:");
    for (idx, alt) in alts.iter().enumerate() {
        if idx > 0 {
            buf.0.push('|');
        }
        match alt {
            CompiledNeedle::Empty => {}
            CompiledNeedle::Byte(byte) => buf.push_hex_escape(*byte),
            CompiledNeedle::NonAscii => buf.0.push_str("[\\x80-\\xff]"),
            CompiledNeedle::Finder(bytes, _) => buf.push_escaped_bytes(bytes),
        }
    }
    buf.0.push(')');
    Some(buf.0)
}
