//! High-throughput SIMD (`memchr`) and carry-free 8-byte SWAR `FileByteProfile`, char-class,
//! Aho-Corasick chunk, and regex matchers.

use crate::direct_match::concepts::screener::types::{FileByteProfile, NonAsciiState};
use crate::direct_match::concepts::vm_ir::schema::CompiledRegex;
use crate::direct_match::concepts::vm_ir::search::MultiNeedleMatch;
use crate::direct_match::schema::internal::{CiLiteralChunk, RegexScreenEntry, ScreenId};
use crate::direct_match::schema::{BitWord, SourceBytes};
use ryo_language::Flag;
use std::cmp::Ordering;
use std::str;

/// Control bytes (`\t`, `\n`, `\r`) excluded from rare control-byte masks.
const COMMON_CTRL_MASK: u32 = (1_u32 << b'\t') | (1_u32 << b'\n') | (1_u32 << b'\r');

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

/// Carry-free 8-byte SWAR detector setting bit 7 (`0x80`) in every lane containing either a
/// non-ASCII byte (`>= 0x80`) or a rare control byte (`< 0x20` excluding `\t`, `\n`, `\r`).
#[inline]
const fn swar_rare_ctrl_or_high(word: u64) -> u64 {
    let high = word & 0x8080_8080_8080_8080;
    let lt20 =
        !((word & 0x6060_6060_6060_6060) + 0x6060_6060_6060_6060) & !word & 0x8080_8080_8080_8080;
    let lo5 = word & 0x1F1F_1F1F_1F1F_1F1F;
    let not_lf = (lo5 ^ 0x0A0A_0A0A_0A0A_0A0A) + 0x7F7F_7F7F_7F7F_7F7F;
    let not_tab = (lo5 ^ 0x0909_0909_0909_0909) + 0x7F7F_7F7F_7F7F_7F7F;
    let not_cr = (lo5 ^ 0x0D0D_0D0D_0D0D_0D0D) + 0x7F7F_7F7F_7F7F_7F7F;
    high | (lt20 & not_lf & not_tab & not_cr)
}

/// Read four little-endian `u64` words from a 32-byte slice chunk.
#[inline]
const fn words_from_32(block: [u8; 32]) -> [u64; 4] {
    [
        u64::from_le_bytes([
            block[0], block[1], block[2], block[3], block[4], block[5], block[6], block[7],
        ]),
        u64::from_le_bytes([
            block[8], block[9], block[10], block[11], block[12], block[13], block[14], block[15],
        ]),
        u64::from_le_bytes([
            block[16], block[17], block[18], block[19], block[20], block[21], block[22], block[23],
        ]),
        u64::from_le_bytes([
            block[24], block[25], block[26], block[27], block[28], block[29], block[30], block[31],
        ]),
    ]
}

/// Pure 4x-unrolled 8-byte SWAR scan testing whether `src` contains any byte `>= 0x80`,
/// stopping immediately at the first non-ASCII 32-byte block / 8-byte word.
#[inline]
fn scan_has_non_ascii(src: &[u8]) -> Flag {
    let (blocks, tail) = src.as_chunks::<32>();
    for &block in blocks {
        let [w0, w1, w2, w3] = words_from_32(block);
        if ((w0 | w1 | w2 | w3) & 0x8080_8080_8080_8080) != 0 {
            return Flag::Raised;
        }
    }
    let (words, rem) = tail.as_chunks::<8>();
    for &chunk in words {
        if (u64::from_le_bytes(chunk) & 0x8080_8080_8080_8080) != 0 {
            return Flag::Raised;
        }
    }
    for &byte in rem {
        if byte >= 0x80 {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Extract up to three byte positions from `mask` (shifted by `base`), clearing them from `mask`.
#[inline]
fn pop_up_to_three_bytes(mask: &mut u128, base: u8) -> (usize, [u8; 3]) {
    let mut out = [0_u8; 3];
    let mut count = 0_usize;
    while *mask != 0 && count < 3 {
        let Ok(bit) = u8::try_from(mask.trailing_zeros()) else {
            break;
        };
        *mask &= *mask - 1;
        if let Some(slot) = out.get_mut(count) {
            *slot = base.wrapping_add(bit);
            count += 1;
        }
    }
    (count, out)
}

/// Result of a SIMD `memchr`/`memchr2`/`memchr3` search.
#[derive(Clone, Copy)]
enum ByteFind {
    /// First matching byte offset inside the searched slice.
    Found(usize),
    /// None of the queried bytes appear in the searched slice.
    Absent,
}

/// SIMD `memchr`/`memchr2`/`memchr3` search for 1..=3 bytes in `hay`, returning matched offset.
#[inline]
fn memchr_up_to_three(hay: &[u8], count: usize, bytes: [u8; 3]) -> ByteFind {
    let found = match count {
        1 => memchr::memchr(bytes[0], hay),
        2 => memchr::memchr2(bytes[0], bytes[1], hay),
        3 => memchr::memchr3(bytes[0], bytes[1], bytes[2], hay),
        _ => None,
    };
    match found {
        Some(pos) => ByteFind::Found(pos),
        None => ByteFind::Absent,
    }
}

/// Record any rare control bytes or high bytes inside `slice` into `(rare_ctrl, present_high)`.
#[cold]
#[inline(never)]
fn record_rare_and_high_bytes(slice: &[u8], rare_ctrl: &mut u32, present_high: &mut u128) {
    for &byte in slice {
        if byte >= 0x80 {
            *present_high |= 1_u128 << (byte - 0x80);
        } else if byte < 0x20 {
            let bit = 1_u32 << byte;
            if (bit & COMMON_CTRL_MASK) == 0 {
                *rare_ctrl |= bit;
            }
        } else {
            // Printable ASCII bytes (`0x20..0x80`) do not affect rare-control or high-byte masks.
        }
    }
}

/// Reset `profile` for a new file.
#[inline]
pub(super) const fn reset_byte_profile(profile: &mut FileByteProfile) {
    *profile = FileByteProfile::empty();
}

/// Cohesive lazy SIMD/SWAR byte-predicate scanner advancing a `FileByteProfile` on demand over `src`.
pub(super) struct ByteProfileScanner<'a> {
    /// Mutable per-file byte profile cache.
    pub(super) profile: &'a mut FileByteProfile,
    /// Borrowed source bytes for the file currently being screened.
    pub(super) src: SourceBytes<'a>,
}

impl ByteProfileScanner<'_> {
    /// Record the highest byte offset inspected by a byte-profile scan on this file.
    #[inline]
    fn note_scanned(&mut self, offset: usize) {
        self.profile.scanned_up_to = self.profile.scanned_up_to.max(offset);
    }

    /// Test whether `self.src` contains any non-ASCII byte (`>= 0x80`) via 4x-unrolled 8-byte SWAR.
    #[inline]
    pub(super) fn has_non_ascii(&mut self) -> Flag {
        match self.profile.non_ascii {
            NonAsciiState::Present => Flag::Raised,
            NonAsciiState::Absent => Flag::Lowered,
            NonAsciiState::Unchecked => {
                let found = scan_has_non_ascii(self.src.0);
                self.profile.non_ascii = if found == Flag::Raised {
                    NonAsciiState::Present
                } else {
                    NonAsciiState::Absent
                };
                found
            }
        }
    }

    /// Scan `self.src` once in a 4x-unrolled carry-free 8-byte SWAR sweep, recording rare control
    /// bytes (`< 0x20` excluding `\t`/`\n`/`\r`) and exact high bytes (`128..256`).
    fn ensure_ctrl_high_scanned(&mut self) {
        if self.profile.ctrl_high_scanned == Flag::Raised {
            return;
        }
        let mut rare_ctrl = 0_u32;
        let mut present_high = 0_u128;
        let (blocks, tail) = self.src.0.as_chunks::<32>();
        for &block in blocks {
            let [w0, w1, w2, w3] = words_from_32(block);
            let combined = swar_rare_ctrl_or_high(w0)
                | swar_rare_ctrl_or_high(w1)
                | swar_rare_ctrl_or_high(w2)
                | swar_rare_ctrl_or_high(w3);
            if combined != 0 {
                record_rare_and_high_bytes(&block, &mut rare_ctrl, &mut present_high);
            }
        }
        let (words, rem) = tail.as_chunks::<8>();
        for &chunk in words {
            if swar_rare_ctrl_or_high(u64::from_le_bytes(chunk)) != 0 {
                record_rare_and_high_bytes(&chunk, &mut rare_ctrl, &mut present_high);
            }
        }
        if !rem.is_empty() {
            record_rare_and_high_bytes(rem, &mut rare_ctrl, &mut present_high);
        }
        self.profile.rare_ctrl_mask = rare_ctrl;
        self.profile.present_high = present_high;
        self.profile.ctrl_high_scanned = Flag::Raised;
        self.profile.non_ascii = if present_high != 0 {
            NonAsciiState::Present
        } else {
            NonAsciiState::Absent
        };
        let rare_domain = u128::from(!COMMON_CTRL_MASK);
        self.profile.ascii_checked |= rare_domain;
        self.profile.ascii_present |= u128::from(rare_ctrl);
        self.note_scanned(self.src.0.len());
    }

    /// Test whether any byte in `ascii_mask` (`0..128`) or `high_mask` (`128..256`) occurs in `self.src`,
    /// dispatching directly to SIMD `memchr`/`memchr2`/`memchr3` and 8-byte SWAR non-ASCII scans.
    #[inline]
    pub(super) fn has_any_mask(&mut self, ascii_mask: u128, high_mask: u128) -> Flag {
        if ascii_mask == 0 && high_mask == 0 {
            return Flag::Lowered;
        }
        if (self.profile.ascii_present & ascii_mask) != 0 {
            return Flag::Raised;
        }
        if high_mask != 0 {
            if high_mask == u128::MAX && self.profile.non_ascii == NonAsciiState::Present {
                return Flag::Raised;
            }
            if self.profile.ctrl_high_scanned == Flag::Raised
                && (self.profile.present_high & high_mask) != 0
            {
                return Flag::Raised;
            }
        }
        let mut unchecked_ascii = ascii_mask & !self.profile.ascii_checked;
        while unchecked_ascii != 0 {
            let (count, needles) = pop_up_to_three_bytes(&mut unchecked_ascii, 0_u8);
            match memchr_up_to_three(self.src.0, count, needles) {
                ByteFind::Found(pos) => {
                    if let Some(&matched) = self.src.0.get(pos)
                        && matched < 128
                    {
                        let bit = 1_u128 << matched;
                        self.profile.ascii_checked |= bit;
                        self.profile.ascii_present |= bit;
                    }
                    self.note_scanned(pos + 1);
                    return Flag::Raised;
                }
                ByteFind::Absent => {
                    for &byte in needles.iter().take(count) {
                        self.profile.ascii_checked |= 1_u128 << byte;
                    }
                    self.note_scanned(self.src.0.len());
                }
            }
        }
        if high_mask == 0 {
            return Flag::Lowered;
        }
        if high_mask == u128::MAX {
            return self.has_non_ascii();
        }
        if self.profile.non_ascii == NonAsciiState::Absent {
            return Flag::Lowered;
        }
        if self.profile.ctrl_high_scanned == Flag::Raised {
            return if (self.profile.present_high & high_mask) != 0 {
                Flag::Raised
            } else {
                Flag::Lowered
            };
        }
        if high_mask.count_ones() <= 3 {
            let mut rem_high = high_mask;
            let (count, needles) = pop_up_to_three_bytes(&mut rem_high, 128_u8);
            return match memchr_up_to_three(self.src.0, count, needles) {
                ByteFind::Found(pos) => {
                    self.profile.non_ascii = NonAsciiState::Present;
                    self.note_scanned(pos + 1);
                    Flag::Raised
                }
                ByteFind::Absent => {
                    self.note_scanned(self.src.0.len());
                    Flag::Lowered
                }
            };
        }
        self.ensure_ctrl_high_scanned();
        if (self.profile.present_high & high_mask) != 0 {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Test whether `self.src` contains a single line of at least `min_len` bytes via SIMD
    /// `memchr::memchr_iter(b'\n', ...)`, stopping immediately on the first qualifying line.
    #[inline]
    pub(super) fn has_line_at_least(&mut self, min_len: usize) -> Flag {
        if min_len == 0 {
            return Flag::Raised;
        }
        if self.profile.max_line_len >= min_len {
            return Flag::Raised;
        }
        if self.profile.line_len_exhausted == Flag::Raised || self.src.0.len() < min_len {
            return Flag::Lowered;
        }
        let start = self.profile.line_len_cursor;
        let Some(tail) = self.src.0.get(start..) else {
            self.profile.line_len_exhausted = Flag::Raised;
            return Flag::Lowered;
        };
        if let Some(prefix) = tail.get(..min_len)
            && memchr::memchr(b'\n', prefix).is_none()
        {
            self.profile.max_line_len = self.profile.max_line_len.max(min_len);
            self.note_scanned(start + min_len);
            return Flag::Raised;
        }
        let mut max_line = self.profile.max_line_len;
        let mut line_start = start;
        for rel_nl in memchr::memchr_iter(b'\n', tail) {
            let nl_pos = start + rel_nl;
            let line_len = nl_pos - line_start;
            if line_len > max_line {
                max_line = line_len;
            }
            line_start = nl_pos + 1;
            if max_line >= min_len {
                self.profile.max_line_len = max_line;
                self.profile.line_len_cursor = line_start;
                self.note_scanned(line_start);
                return Flag::Raised;
            }
        }
        let last_len = self.src.0.len() - line_start;
        if last_len > max_line {
            max_line = last_len;
        }
        self.profile.max_line_len = max_line;
        self.profile.line_len_cursor = self.src.0.len();
        self.profile.line_len_exhausted = Flag::Raised;
        self.note_scanned(self.src.0.len());
        if max_line >= min_len {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Pre-check a `RegexScreenEntry::CharClass` against rare control bytes and UTF-8 lead bytes.
    #[inline]
    pub(super) fn check_char_class(
        &mut self,
        control_mask: u32,
        unicode_lead_mask: [u64; 2],
    ) -> CharClassProfileHit {
        let ctrl_bits = control_mask & !COMMON_CTRL_MASK;
        let lead_bits = u128_from_pair(unicode_lead_mask);
        if ctrl_bits == 0 {
            if lead_bits == 0 || self.has_non_ascii() == Flag::Lowered {
                return CharClassProfileHit::Absent;
            }
            self.ensure_ctrl_high_scanned();
            return if (self.profile.present_high & lead_bits) != 0 {
                CharClassProfileHit::MayHaveUnicode
            } else {
                CharClassProfileHit::Absent
            };
        }
        self.ensure_ctrl_high_scanned();
        if (self.profile.rare_ctrl_mask & ctrl_bits) != 0 {
            CharClassProfileHit::ControlByte
        } else if lead_bits != 0 && (self.profile.present_high & lead_bits) != 0 {
            CharClassProfileHit::MayHaveUnicode
        } else {
            CharClassProfileHit::Absent
        }
    }

    /// Pre-check a `RegexScreenEntry::NonPrintable` against rare control bytes and non-ASCII bytes.
    #[inline]
    pub(super) fn check_non_printable(&mut self, control_mask: u32, needs_non_ascii: Flag) -> Flag {
        let ctrl_bits = control_mask & !COMMON_CTRL_MASK;
        if ctrl_bits == 0 {
            return if needs_non_ascii == Flag::Raised {
                self.has_non_ascii()
            } else {
                Flag::Lowered
            };
        }
        self.ensure_ctrl_high_scanned();
        if (self.profile.rare_ctrl_mask & ctrl_bits) != 0
            || (needs_non_ascii == Flag::Raised && self.profile.present_high != 0)
        {
            Flag::Raised
        } else {
            Flag::Lowered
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
    reset_byte_profile(&mut profile);
    let mut scanner = ByteProfileScanner {
        profile: &mut profile,
        src,
    };
    scanner.ensure_ctrl_high_scanned();
    if track_line_len == Flag::Raised {
        let mut max_line = 0_usize;
        let mut line_start = 0_usize;
        for nl_pos in memchr::memchr_iter(b'\n', src.0) {
            let line_len = nl_pos - line_start;
            if line_len > max_line {
                max_line = line_len;
            }
            line_start = nl_pos + 1;
        }
        let last_len = src.0.len() - line_start;
        profile.max_line_len = max_line.max(last_len);
    }
    let non_ascii = if profile.present_high != 0 {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    (profile.rare_ctrl_mask, non_ascii, profile.max_line_len)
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
            if scanner.check_non_printable(*control_mask, *needs_non_ascii) == Flag::Raised {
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
