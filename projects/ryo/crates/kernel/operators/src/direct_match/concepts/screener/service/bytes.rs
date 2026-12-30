//! High-throughput SIMD (`memchr`) and carry-free 8-byte SWAR `FileByteProfile`, char-class,
//! Aho-Corasick chunk, and regex matchers.

#[cfg(test)]
use super::super::types::ByteProfileSnapshot;
use super::super::types::{
    AsciiByteMask, AsciiMaskPair, ByteFind, ByteNeedle, CharClassProfileHit, ControlByteMask,
    FileByteProfile, HighByteMask, LineLen, NeedleBatch, NeedleCount, NonAsciiState, RareHighMasks,
    RawBitMask, ScreenByteOffset, ScreenWorkerScratch, SwarBlock, SwarQuad, SwarWord,
};
use super::bytes_regex;
use crate::direct_match::concepts::screen_ir::schema::{
    CiLiteralChunk, RegexScreenEntry, ScreenId,
};
use crate::direct_match::concepts::vm_ir::schema::SourceBytes;
use crate::direct_match::concepts::vm_search::schema::MultiNeedleMatch;
use ryo_language::Flag;

/// Control bytes (`\t`, `\n`, `\r`) excluded from rare control-byte masks.
const COMMON_CTRL_MASK: u32 = (1_u32 << b'\t') | (1_u32 << b'\n') | (1_u32 << b'\r');
/// Bit mask setting bit 7 (`0x80`) in every lane of a 64-bit SWAR word.
const SWAR_HIGH_BITS: u64 = 0x8080_8080_8080_8080;
/// Bit mask selecting bits 5..7 (`0x60`) in every lane of a 64-bit SWAR word.
const SWAR_UPPER_PRINTABLE: u64 = 0x6060_6060_6060_6060;
/// Bit mask selecting low 5 bits (`0x1F`) in every lane of a 64-bit SWAR word.
const SWAR_LOW_FIVE: u64 = 0x1F1F_1F1F_1F1F_1F1F;
/// Carry-free lane bias (`0x7F`) in every lane of a 64-bit SWAR word.
const SWAR_LANE_BIAS: u64 = 0x7F7F_7F7F_7F7F_7F7F;
/// Broadcast `\n` byte across all 8 SWAR lanes.
const SWAR_LF: u64 = 0x0A0A_0A0A_0A0A_0A0A;
/// Broadcast `\t` byte across all 8 SWAR lanes.
const SWAR_TAB: u64 = 0x0909_0909_0909_0909;
/// Broadcast `\r` byte across all 8 SWAR lanes.
const SWAR_CR: u64 = 0x0D0D_0D0D_0D0D_0D0D;
/// ASCII upper exclusive bound (`128`).
const ASCII_LIMIT: u8 = 0x80;
/// Control-byte upper exclusive bound (`0x20`).
const CTRL_LIMIT: u8 = 0x20;
/// Bit shift converting an ASCII byte into its 64-bit word index.
const BYTE_WORD_SHIFT: u8 = 6;
/// Bit mask extracting a byte's bit position inside a 64-bit word.
const BYTE_WORD_MASK: u8 = 63;
/// Bit shift converting a global `ScreenId` into its 64-bit word index.
const WORD_SHIFT: u32 = 6;
/// Bit mask extracting a `ScreenId` bit offset inside one 64-bit word.
const WORD_MASK: usize = 63;
/// Shift placing the high 64-bit word inside a 128-bit mask.
const HALF_MASK_SHIFT: u32 = 64;
/// Width of one 8-byte SWAR chunk.
const SWAR_CHUNK_BYTES: usize = 8;
/// Width of one 32-byte unrolled SWAR block.
const SWAR_BLOCK_BYTES: usize = 32;
/// Maximum number of needles handled by `memchr3`.
const MAX_MEMCHR_NEEDLES: u32 = 3;
/// Maximum local pattern ordinal inside a 64-bit CI chunk bitset.
const CI_CHUNK_MAX_PATTERNS: usize = 64;

impl AsciiMaskPair {
    /// Convert this two-word `[u64; 2]` 128-bit mask into a `u128`.
    #[inline]
    pub(super) fn to_ascii_mask(self) -> AsciiByteMask {
        AsciiByteMask(u128::from(self.0[0]) | (u128::from(self.0[1]) << HALF_MASK_SHIFT))
    }

    /// Convert this two-word `[u64; 2]` 128-bit mask into a high-byte `u128` mask.
    #[inline]
    pub(super) fn to_high_mask(self) -> HighByteMask {
        HighByteMask(u128::from(self.0[0]) | (u128::from(self.0[1]) << HALF_MASK_SHIFT))
    }

    /// Test whether an ASCII byte is present in this 128-bit ASCII bitset.
    #[inline]
    pub(super) fn contains_byte(self, byte: ByteNeedle) -> Flag {
        if byte.0 < ASCII_LIMIT {
            let word_idx = usize::from(byte.0 >> BYTE_WORD_SHIFT);
            if let Some(&word) = self.0.get(word_idx)
                && (word & (1_u64 << (byte.0 & BYTE_WORD_MASK))) != 0
            {
                return Flag::Raised;
            }
        }
        Flag::Lowered
    }
}

/// Carry-free 8-byte SWAR detector setting bit 7 (`0x80`) in every lane containing either a
/// non-ASCII byte (`>= 0x80`) or a rare control byte (`< 0x20` excluding `\t`, `\n`, `\r`).
#[inline]
const fn swar_rare_ctrl_or_high(word: SwarWord) -> SwarWord {
    let raw = word.0;
    let high = raw & SWAR_HIGH_BITS;
    let lt20 = !((raw & SWAR_UPPER_PRINTABLE) + SWAR_UPPER_PRINTABLE) & !raw & SWAR_HIGH_BITS;
    let lo5 = raw & SWAR_LOW_FIVE;
    let not_lf = (lo5 ^ SWAR_LF) + SWAR_LANE_BIAS;
    let not_tab = (lo5 ^ SWAR_TAB) + SWAR_LANE_BIAS;
    let not_cr = (lo5 ^ SWAR_CR) + SWAR_LANE_BIAS;
    SwarWord(high | (lt20 & not_lf & not_tab & not_cr))
}

/// Read four little-endian `u64` words from a 32-byte slice chunk.
#[inline]
const fn words_from_32(block: SwarBlock) -> SwarQuad {
    let bytes = block.0;
    SwarQuad([
        u64::from_le_bytes([
            bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        ]),
        u64::from_le_bytes([
            bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15],
        ]),
        u64::from_le_bytes([
            bytes[16], bytes[17], bytes[18], bytes[19], bytes[20], bytes[21], bytes[22], bytes[23],
        ]),
        u64::from_le_bytes([
            bytes[24], bytes[25], bytes[26], bytes[27], bytes[28], bytes[29], bytes[30], bytes[31],
        ]),
    ])
}

/// Pure 4x-unrolled 8-byte SWAR scan testing whether `src` contains any byte `>= 0x80`,
/// stopping immediately at the first non-ASCII 32-byte block / 8-byte word.
#[inline]
fn scan_has_non_ascii(src: SourceBytes<'_>) -> Flag {
    let (blocks, tail) = src.0.as_chunks::<SWAR_BLOCK_BYTES>();
    for &block in blocks {
        let SwarQuad([w0, w1, w2, w3]) = words_from_32(SwarBlock(block));
        if ((w0 | w1 | w2 | w3) & SWAR_HIGH_BITS) != 0 {
            return Flag::Raised;
        }
    }
    let (words, rem) = tail.as_chunks::<SWAR_CHUNK_BYTES>();
    for &chunk in words {
        if (u64::from_le_bytes(chunk) & SWAR_HIGH_BITS) != 0 {
            return Flag::Raised;
        }
    }
    for &byte in rem {
        if byte >= ASCII_LIMIT {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

impl AsciiByteMask {
    /// Extract up to three byte positions from `self` (shifted by `base`), clearing them from `self`.
    #[inline]
    fn pop_up_to_three(&mut self, base: ByteNeedle) -> NeedleBatch {
        let mut needles = [ByteNeedle(0); 3];
        let mut count = 0_usize;
        if self.0 != 0
            && let Ok(bit) = u8::try_from(self.0.trailing_zeros())
        {
            self.0 &= self.0 - 1;
            needles[0] = ByteNeedle(base.0.wrapping_add(bit));
            count = 1;
        }
        if self.0 != 0
            && let Ok(bit) = u8::try_from(self.0.trailing_zeros())
        {
            self.0 &= self.0 - 1;
            needles[1] = ByteNeedle(base.0.wrapping_add(bit));
            count = 2;
        }
        if self.0 != 0
            && let Ok(bit) = u8::try_from(self.0.trailing_zeros())
        {
            self.0 &= self.0 - 1;
            needles[2] = ByteNeedle(base.0.wrapping_add(bit));
            count = 3;
        }
        NeedleBatch {
            count: NeedleCount(count),
            needles,
        }
    }
}

/// SIMD `memchr`/`memchr2`/`memchr3` search for 1..=3 bytes in `hay`, returning matched offset.
#[inline]
fn memchr_up_to_three(hay: SourceBytes<'_>, batch: NeedleBatch) -> ByteFind {
    let found = match batch.count.0 {
        1 => memchr::memchr(batch.needles[0].0, hay.0),
        2 => memchr::memchr2(batch.needles[0].0, batch.needles[1].0, hay.0),
        3 => memchr::memchr3(
            batch.needles[0].0,
            batch.needles[1].0,
            batch.needles[2].0,
            hay.0,
        ),
        _ => None,
    };
    match found {
        Some(pos) => ByteFind::Found(ScreenByteOffset(pos)),
        None => ByteFind::Absent,
    }
}

impl RareHighMasks {
    /// Record any rare control bytes or high bytes inside `slice` into `self`.
    #[cold]
    #[inline(never)]
    fn record_slice(&mut self, slice: SourceBytes<'_>) {
        for &byte in slice.0 {
            if byte >= ASCII_LIMIT {
                self.present_high.0 |= 1_u128 << (byte - ASCII_LIMIT);
            } else if byte < CTRL_LIMIT {
                let bit = 1_u32 << byte;
                if (bit & COMMON_CTRL_MASK) == 0 {
                    self.rare_ctrl.0 |= bit;
                }
            } else {
                // Printable ASCII bytes (`0x20..0x80`) do not affect rare-control or high-byte masks.
            }
        }
    }
}

impl FileByteProfile {
    /// Reset this byte profile for a new file.
    #[inline]
    pub(super) const fn reset(&mut self) {
        *self = Self::empty();
    }

    /// Record the highest byte offset inspected by a byte-profile scan on this file.
    #[inline]
    fn note_scanned(&mut self, offset: ScreenByteOffset) {
        if offset.0 > self.scanned_up_to.0 {
            self.scanned_up_to = offset;
        }
    }

    /// Test whether `src` contains any non-ASCII byte (`>= 0x80`) via 4x-unrolled 8-byte SWAR.
    #[inline]
    pub(super) fn has_non_ascii(&mut self, src: SourceBytes<'_>) -> Flag {
        match self.non_ascii {
            NonAsciiState::Present => Flag::Raised,
            NonAsciiState::Absent => Flag::Lowered,
            NonAsciiState::Unchecked => {
                let found = scan_has_non_ascii(src);
                self.non_ascii = if found == Flag::Raised {
                    NonAsciiState::Present
                } else {
                    NonAsciiState::Absent
                };
                found
            }
        }
    }

    /// Scan `src` once in a 4x-unrolled carry-free 8-byte SWAR sweep, recording rare control
    /// bytes (`< 0x20` excluding `\t`/`\n`/`\r`) and exact high bytes (`128..256`).
    pub(super) fn ensure_ctrl_high_scanned(&mut self, src: SourceBytes<'_>) {
        if self.ctrl_high_scanned == Flag::Raised {
            return;
        }
        let mut masks = RareHighMasks {
            rare_ctrl: ControlByteMask(0),
            present_high: HighByteMask(0),
        };
        let (blocks, tail) = src.0.as_chunks::<SWAR_BLOCK_BYTES>();
        for &block in blocks {
            let SwarQuad([w0, w1, w2, w3]) = words_from_32(SwarBlock(block));
            let combined = swar_rare_ctrl_or_high(SwarWord(w0)).0
                | swar_rare_ctrl_or_high(SwarWord(w1)).0
                | swar_rare_ctrl_or_high(SwarWord(w2)).0
                | swar_rare_ctrl_or_high(SwarWord(w3)).0;
            if combined != 0 {
                masks.record_slice(SourceBytes(&block));
            }
        }
        let (words, rem) = tail.as_chunks::<SWAR_CHUNK_BYTES>();
        for &chunk in words {
            if swar_rare_ctrl_or_high(SwarWord(u64::from_le_bytes(chunk))).0 != 0 {
                masks.record_slice(SourceBytes(&chunk));
            }
        }
        if !rem.is_empty() {
            masks.record_slice(SourceBytes(rem));
        }
        self.rare_ctrl_mask = masks.rare_ctrl;
        self.present_high = masks.present_high;
        self.ctrl_high_scanned = Flag::Raised;
        self.non_ascii = if masks.present_high.0 != 0 {
            NonAsciiState::Present
        } else {
            NonAsciiState::Absent
        };
        let rare_domain = u128::from(!COMMON_CTRL_MASK);
        self.ascii_checked.0 |= rare_domain;
        self.ascii_present.0 |= u128::from(masks.rare_ctrl.0);
        self.note_scanned(ScreenByteOffset(src.0.len()));
    }

    /// Test whether any byte in `ascii_mask` (`0..128`) or `high_mask` (`128..256`) occurs in `src`,
    /// dispatching directly to SIMD `memchr`/`memchr2`/`memchr3` and 8-byte SWAR non-ASCII scans.
    #[inline]
    pub(super) fn has_any_mask(
        &mut self,
        src: SourceBytes<'_>,
        ascii_mask: AsciiByteMask,
        high_mask: HighByteMask,
    ) -> Flag {
        if ascii_mask.0 == 0 && high_mask.0 == 0 {
            return Flag::Lowered;
        }
        if (self.ascii_present.0 & ascii_mask.0) != 0 {
            return Flag::Raised;
        }
        if high_mask.0 != 0 {
            if high_mask.0 == u128::MAX && self.non_ascii == NonAsciiState::Present {
                return Flag::Raised;
            }
            if self.ctrl_high_scanned == Flag::Raised && (self.present_high.0 & high_mask.0) != 0 {
                return Flag::Raised;
            }
        }
        let mut unchecked_ascii = AsciiByteMask(ascii_mask.0 & !self.ascii_checked.0);
        while unchecked_ascii.0 != 0 {
            let before = unchecked_ascii.0;
            let batch = unchecked_ascii.pop_up_to_three(ByteNeedle(0));
            match memchr_up_to_three(src, batch) {
                ByteFind::Found(pos) => {
                    if let Some(&matched) = src.0.get(pos.0)
                        && matched < ASCII_LIMIT
                    {
                        let bit = 1_u128 << matched;
                        self.ascii_checked.0 |= bit;
                        self.ascii_present.0 |= bit;
                    }
                    self.note_scanned(ScreenByteOffset(pos.0 + 1));
                    return Flag::Raised;
                }
                ByteFind::Absent => {
                    self.ascii_checked.0 |= before ^ unchecked_ascii.0;
                    self.note_scanned(ScreenByteOffset(src.0.len()));
                }
            }
        }
        if high_mask.0 == 0 {
            return Flag::Lowered;
        }
        if high_mask.0 == u128::MAX {
            return self.has_non_ascii(src);
        }
        if self.non_ascii == NonAsciiState::Absent {
            return Flag::Lowered;
        }
        if self.ctrl_high_scanned == Flag::Raised {
            return if (self.present_high.0 & high_mask.0) != 0 {
                Flag::Raised
            } else {
                Flag::Lowered
            };
        }
        if high_mask.0.count_ones() <= MAX_MEMCHR_NEEDLES {
            let mut rem_high = AsciiByteMask(high_mask.0);
            let batch = rem_high.pop_up_to_three(ByteNeedle(ASCII_LIMIT));
            return match memchr_up_to_three(src, batch) {
                ByteFind::Found(pos) => {
                    self.non_ascii = NonAsciiState::Present;
                    self.note_scanned(ScreenByteOffset(pos.0 + 1));
                    Flag::Raised
                }
                ByteFind::Absent => {
                    self.note_scanned(ScreenByteOffset(src.0.len()));
                    Flag::Lowered
                }
            };
        }
        self.ensure_ctrl_high_scanned(src);
        if (self.present_high.0 & high_mask.0) != 0 {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Test whether `src` contains a single line of at least `min_len` bytes via SIMD
    /// `memchr::memchr_iter(b'\n', ...)`, stopping immediately on the first qualifying line.
    #[inline]
    pub(super) fn has_line_at_least(&mut self, src: SourceBytes<'_>, min_len: LineLen) -> Flag {
        if min_len.0 == 0 {
            return Flag::Raised;
        }
        if self.max_line_len.0 >= min_len.0 {
            return Flag::Raised;
        }
        if self.line_len_exhausted == Flag::Raised || src.0.len() < min_len.0 {
            return Flag::Lowered;
        }
        let start = self.line_len_cursor.0;
        let Some(tail) = src.0.get(start..) else {
            self.line_len_exhausted = Flag::Raised;
            return Flag::Lowered;
        };
        if let Some(prefix) = tail.get(..min_len.0)
            && memchr::memchr(b'\n', prefix).is_none()
        {
            self.max_line_len = LineLen(self.max_line_len.0.max(min_len.0));
            self.note_scanned(ScreenByteOffset(start + min_len.0));
            return Flag::Raised;
        }
        let mut max_line = self.max_line_len.0;
        let mut line_start = start;
        for rel_nl in memchr::memchr_iter(b'\n', tail) {
            let nl_pos = start + rel_nl;
            let line_len = nl_pos - line_start;
            if line_len > max_line {
                max_line = line_len;
            }
            line_start = nl_pos + 1;
            if max_line >= min_len.0 {
                self.max_line_len = LineLen(max_line);
                self.line_len_cursor = ScreenByteOffset(line_start);
                self.note_scanned(ScreenByteOffset(line_start));
                return Flag::Raised;
            }
        }
        let last_len = src.0.len() - line_start;
        if last_len > max_line {
            max_line = last_len;
        }
        self.max_line_len = LineLen(max_line);
        self.line_len_cursor = ScreenByteOffset(src.0.len());
        self.line_len_exhausted = Flag::Raised;
        self.note_scanned(ScreenByteOffset(src.0.len()));
        if max_line >= min_len.0 {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Pre-check a `RegexScreenEntry::CharClass` against rare control bytes and UTF-8 lead bytes.
    #[inline]
    fn check_char_class(
        &mut self,
        src: SourceBytes<'_>,
        control_mask: ControlByteMask,
        unicode_lead_mask: AsciiMaskPair,
    ) -> CharClassProfileHit {
        let ctrl_bits = control_mask.0 & !COMMON_CTRL_MASK;
        let lead_bits = unicode_lead_mask.to_high_mask().0;
        if ctrl_bits == 0 {
            if lead_bits == 0 || self.has_non_ascii(src) == Flag::Lowered {
                return CharClassProfileHit::Absent;
            }
            self.ensure_ctrl_high_scanned(src);
            return if (self.present_high.0 & lead_bits) != 0 {
                CharClassProfileHit::MayHaveUnicode
            } else {
                CharClassProfileHit::Absent
            };
        }
        self.ensure_ctrl_high_scanned(src);
        if (self.rare_ctrl_mask.0 & ctrl_bits) != 0 {
            CharClassProfileHit::ControlByte
        } else if lead_bits != 0 && (self.present_high.0 & lead_bits) != 0 {
            CharClassProfileHit::MayHaveUnicode
        } else {
            CharClassProfileHit::Absent
        }
    }

    /// Pre-check an ASCII-only `RegexScreenEntry::NonPrintable` against rare control bytes.
    #[inline]
    fn check_non_printable_ascii(
        &mut self,
        src: SourceBytes<'_>,
        control_mask: ControlByteMask,
    ) -> Flag {
        let ctrl_bits = control_mask.0 & !COMMON_CTRL_MASK;
        if ctrl_bits == 0 {
            return Flag::Lowered;
        }
        self.ensure_ctrl_high_scanned(src);
        if (self.rare_ctrl_mask.0 & ctrl_bits) != 0 {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Pre-check a Unicode-aware `RegexScreenEntry::NonPrintable` against control and high bytes.
    #[inline]
    fn check_non_printable_unicode(
        &mut self,
        src: SourceBytes<'_>,
        control_mask: ControlByteMask,
    ) -> Flag {
        let ctrl_bits = control_mask.0 & !COMMON_CTRL_MASK;
        if ctrl_bits == 0 {
            return self.has_non_ascii(src);
        }
        self.ensure_ctrl_high_scanned(src);
        if (self.rare_ctrl_mask.0 & ctrl_bits) != 0 || self.present_high.0 != 0 {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Evaluate a non-CI regex screen entry against `src` using this shared lazy byte profile.
    pub(super) fn regex_screen_matches(
        &mut self,
        entry: &RegexScreenEntry,
        src: SourceBytes<'_>,
    ) -> Flag {
        match entry {
            RegexScreenEntry::General(regex) => {
                if regex.0.is_match(src.0) {
                    Flag::Raised
                } else {
                    Flag::Lowered
                }
            }
            RegexScreenEntry::Unused
            | RegexScreenEntry::CiAscii(_)
            | RegexScreenEntry::CiAsciiEscape(_) => Flag::Lowered,
            RegexScreenEntry::AsciiMask(mask) => {
                self.has_any_mask(src, AsciiMaskPair(*mask).to_ascii_mask(), HighByteMask(0))
            }
            RegexScreenEntry::MinLineLen(min_len) => {
                self.has_line_at_least(src, LineLen(min_len.0))
            }
            RegexScreenEntry::CharClass {
                control_mask,
                unicode_lead_mask,
                ..
            } => match self.check_char_class(
                src,
                ControlByteMask(*control_mask),
                AsciiMaskPair(*unicode_lead_mask),
            ) {
                CharClassProfileHit::ControlByte => Flag::Raised,
                CharClassProfileHit::MayHaveUnicode => {
                    bytes_regex::scan_unicode_char_class(src, entry)
                }
                CharClassProfileHit::Absent => Flag::Lowered,
            },
            RegexScreenEntry::NonPrintable {
                control_mask,
                needs_non_ascii,
                regex,
            } => {
                let candidate = if *needs_non_ascii == Flag::Raised {
                    self.check_non_printable_unicode(src, ControlByteMask(*control_mask))
                } else {
                    self.check_non_printable_ascii(src, ControlByteMask(*control_mask))
                };
                if candidate == Flag::Raised && regex.0.is_match(src.0) {
                    Flag::Raised
                } else {
                    Flag::Lowered
                }
            }
        }
    }

    /// Scan `src` completely and return observed control, non-ASCII, and line-length metrics (unit tests only).
    #[cfg(test)]
    pub(super) fn scan_full_for_test(
        &mut self,
        src: SourceBytes<'_>,
        track_line_len: Flag,
    ) -> ByteProfileSnapshot {
        self.reset();
        self.ensure_ctrl_high_scanned(src);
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
            self.max_line_len = LineLen(max_line.max(last_len));
        }
        let has_non_ascii = if self.present_high.0 != 0 {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        ByteProfileSnapshot {
            rare_ctrl_mask: self.rare_ctrl_mask,
            has_non_ascii,
            max_line_len: self.max_line_len,
        }
    }
}

/// Find the first match in an ASCII case-insensitive chunk and return the earliest resume offset.
#[inline]
fn ci_find_first(chunk: &CiLiteralChunk, src: SourceBytes<'_>) -> MultiNeedleMatch {
    match chunk.ac.0.find(src.0) {
        Some(found) => MultiNeedleMatch::Found {
            pattern: found.pattern().as_usize(),
            resume_at: found.end().saturating_sub(chunk.max_pat_len),
        },
        None => MultiNeedleMatch::Absent,
    }
}

impl ScreenWorkerScratch {
    /// Mark every global `ScreenId` corresponding to a set bit in `seen` into `self.ci_present_bits`.
    #[inline]
    fn record_ci_seen_bits(&mut self, seen: RawBitMask, ids: &[ScreenId]) {
        let mut rem = seen.0;
        while rem != 0 {
            let Ok(bit) = usize::try_from(rem.trailing_zeros()) else {
                break;
            };
            rem &= rem - 1;
            if let Some(&id) = ids.get(bit)
                && let Some(word) = self.ci_present_bits.get_mut(id.0 >> WORD_SHIFT)
            {
                word.0 |= 1_u64 << (id.0 & WORD_MASK);
            }
        }
    }

    /// Scan one ASCII case-insensitive chunk using `find_first` + bounded O(N) overlapping tail scan.
    #[inline]
    pub(super) fn scan_ci_chunk(&mut self, chunk: &CiLiteralChunk, src: SourceBytes<'_>) {
        let MultiNeedleMatch::Found { pattern, resume_at } = ci_find_first(chunk, src) else {
            return;
        };
        let mut seen = 0_u64;
        let all = chunk.local_all;
        if pattern < CI_CHUNK_MAX_PATTERNS {
            seen |= 1_u64 << pattern;
        }
        if seen != all
            && let Some(tail) = src.0.get(resume_at..)
        {
            for found in chunk.ac.0.find_overlapping_iter(tail) {
                let pat = found.pattern().as_usize();
                if pat < CI_CHUNK_MAX_PATTERNS {
                    seen |= 1_u64 << pat;
                    if seen == all {
                        break;
                    }
                }
            }
        }
        self.record_ci_seen_bits(RawBitMask(seen), &chunk.ids);
    }
}
