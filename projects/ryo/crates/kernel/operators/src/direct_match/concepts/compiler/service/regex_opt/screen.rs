//! HIR-based pre-parse needle extraction, CI-word scanning, and screen-entry lowering.

use super::super::super::constants::{ASCII_LIMIT, WORD_MASK, WORD_SHIFT};
use super::super::super::types::{
    ByteBox, ByteBuf, CiAsciiWords, CompilerByte, FourWordMask, RegexScreenSpec, UnicodeClass,
};
use super::super::classify;
use super::unwrap_cap;
use crate::direct_match::concepts::vm_ir::schema::{CompiledNeedle, RequiredNeedle};
use crate::direct_match::concepts::vm_ir::search::CompiledByteRegex;
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::internal::{RegexScreenEntry, ScreenId};
use regex_syntax::hir::literal::{Extractor, Literal};
use regex_syntax::hir::{Class, ClassUnicode, Hir, HirKind};
use rustc_hash::FxHashSet;
use ryo_language::Flag;
use std::slice;

/// Sets the bit corresponding to `byte` inside a 256-bit four-word mask.
fn set_four_word_bit(mask: &mut [u64; 4], byte: u8) {
    if let Some(word) = mask.get_mut(usize::from(byte >> WORD_SHIFT)) {
        *word |= 1_u64 << (byte & WORD_MASK);
    }
}

/// Computes the bitmask contribution of byte range `lo..=hi` for 64-bit word `word_idx` (`0..4`).
#[inline]
fn word_range_bits(word_idx: u8, lo: u8, hi: u8) -> u64 {
    let base = word_idx * 64;
    let end = base + 63;
    if hi < base || lo > end {
        return 0;
    }
    let start_in = lo.saturating_sub(base);
    let end_in = hi.min(end) - base;
    let width = u32::from(end_in - start_in) + 1;
    (u64::MAX >> (64 - width)) << u32::from(start_in)
}

/// Sets every bit in `lo..=hi` inside a 256-bit four-word mask in O(1).
fn set_four_word_range(mask: &mut [u64; 4], lo: u8, hi: u8) {
    mask[0] |= word_range_bits(0, lo, hi);
    mask[1] |= word_range_bits(1, lo, hi);
    mask[2] |= word_range_bits(2, lo, hi);
    mask[3] |= word_range_bits(3, lo, hi);
}

/// Sets every bit in `lo..=hi` (`0..128`) inside a 128-bit two-word mask in O(1).
fn set_two_word_range(mask: &mut [u64; 2], lo: u8, hi: u8) {
    mask[0] |= word_range_bits(0, lo, hi);
    mask[1] |= word_range_bits(1, lo, hi);
}

/// Adds a disjunction needle group when `lits` has `1..=6` non-empty HIR literals.
fn add_nonempty_hir_literals(lits: &[Literal], out: &mut Vec<RequiredNeedle>) {
    if lits.is_empty() || lits.len() > 6 {
        return;
    }
    let mut compiled = Vec::with_capacity(lits.len());
    for lit in lits {
        let raw = lit.as_bytes();
        if raw.is_empty() {
            return;
        }
        compiled.push(CompiledNeedle::from(Box::<[u8]>::from(raw)));
    }
    classify::add_needle(out, RequiredNeedle::AnyOf(compiled.into_boxed_slice()));
}

/// Extracts required literal needles from `hir` and appends them into `out`.
pub(super) fn extract_hir_needles(hir: &Hir, out: &mut Vec<RequiredNeedle>) {
    let parts: &[Hir] = match hir.kind() {
        HirKind::Concat(subs) => subs,
        HirKind::Empty
        | HirKind::Literal(_)
        | HirKind::Class(_)
        | HirKind::Look(_)
        | HirKind::Repetition(_)
        | HirKind::Capture(_)
        | HirKind::Alternation(_) => slice::from_ref(hir),
    };
    for sub in parts {
        let seq = Extractor::new().extract(sub);
        let Some(lits) = seq.literals() else { continue };
        if let Some(prefix) = seq.longest_common_prefix().filter(|pref| !pref.is_empty()) {
            classify::add_needle(
                out,
                RequiredNeedle::AnyOf(Box::new([CompiledNeedle::from(Box::<[u8]>::from(prefix))])),
            );
        } else if let Some(suffix) = seq.longest_common_suffix().filter(|suf| !suf.is_empty()) {
            classify::add_needle(
                out,
                RequiredNeedle::AnyOf(Box::new([CompiledNeedle::from(Box::<[u8]>::from(suffix))])),
            );
        } else {
            add_nonempty_hir_literals(lits, out);
        }
    }
}

/// Returns the single ASCII lowercase byte matched case-insensitively by `hir`, or zero.
fn ci_byte(hir: &Hir) -> CompilerByte {
    match hir.kind() {
        HirKind::Literal(lit) => {
            if let [byte] = lit.0.as_ref()
                && byte.is_ascii_graphic()
            {
                CompilerByte(byte.to_ascii_lowercase())
            } else {
                CompilerByte(0)
            }
        }
        HirKind::Class(Class::Bytes(cb)) => {
            let mut found = 0_u8;
            for range in cb.ranges() {
                if range.start() != range.end() {
                    return CompilerByte(0);
                }
                let byte = range.start();
                if !byte.is_ascii_alphabetic() {
                    return CompilerByte(0);
                }
                let low = byte.to_ascii_lowercase();
                if found == 0 {
                    found = low;
                } else if found != low {
                    return CompilerByte(0);
                } else {
                    // Matches the previously observed folded letter.
                }
            }
            CompilerByte(found)
        }
        HirKind::Class(Class::Unicode(cu)) => {
            let mut found = 0_u8;
            for range in cu.ranges() {
                if range.end() > '\x7f' || range.start() != range.end() {
                    return CompilerByte(0);
                }
                let byte = u8::try_from(u32::from(range.start())).unwrap_or(0);
                if !byte.is_ascii_alphabetic() {
                    return CompilerByte(0);
                }
                let low = byte.to_ascii_lowercase();
                if found == 0 {
                    found = low;
                } else if found != low {
                    return CompilerByte(0);
                } else {
                    // Matches the previously observed folded letter.
                }
            }
            CompilerByte(found)
        }
        HirKind::Empty
        | HirKind::Look(_)
        | HirKind::Repetition(_)
        | HirKind::Capture(_)
        | HirKind::Concat(_)
        | HirKind::Alternation(_) => CompilerByte(0),
    }
}

/// Scratch accumulator for building a contiguous case-insensitive ASCII word candidate.
struct CiWordBuf {
    /// Accumulated lowercased ASCII bytes.
    bytes: Vec<u8>,
    /// Raised once at least one ASCII alphabetic byte has been appended.
    has_alpha: Flag,
}

/// Appends lowercased `bytes` into `cur` if all bytes are ASCII graphic, updating `cur.has_alpha`.
fn try_append_ascii_graphic(bytes: &[u8], cur: &mut CiWordBuf) -> Flag {
    for &byte in bytes {
        if !byte.is_ascii_graphic() {
            return Flag::Lowered;
        }
    }
    for &byte in bytes {
        let low = byte.to_ascii_lowercase();
        if low.is_ascii_alphabetic() {
            cur.has_alpha = Flag::Raised;
        }
        cur.bytes.push(low);
    }
    Flag::Raised
}

/// Flushes `cur` into `best` when longer and alphabetic, then clears `cur`.
fn flush_ci_word(cur: &mut CiWordBuf, best: &mut ByteBuf) {
    if cur.bytes.len() > best.0.len() && cur.has_alpha == Flag::Raised {
        best.0.clone_from(&cur.bytes);
    }
    cur.bytes.clear();
    cur.has_alpha = Flag::Lowered;
}

/// Worklist frame for iterative `scan_ci_word` traversal.
enum CiScanFrame<'a> {
    /// Inspect an HIR node independently (with an empty current-word buffer).
    Node(&'a Hir),
    /// Continue scanning consecutive parts of a `Concat` into the shared current-word buffer.
    Concat(&'a [Hir]),
}

/// Iteratively scans `root` for the longest required contiguous case-insensitive ASCII word.
fn scan_ci_word(root: &Hir, best: &mut ByteBuf) {
    let mut stack = vec![CiScanFrame::Node(root)];
    let mut cur = CiWordBuf {
        bytes: Vec::new(),
        has_alpha: Flag::Lowered,
    };
    while let Some(frame) = stack.pop() {
        match frame {
            CiScanFrame::Node(hir) => match hir.kind() {
                HirKind::Capture(cap) => stack.push(CiScanFrame::Node(&cap.sub)),
                HirKind::Repetition(rep) if rep.min >= 1 => stack.push(CiScanFrame::Node(&rep.sub)),
                HirKind::Concat(parts) if !parts.is_empty() => {
                    stack.push(CiScanFrame::Concat(parts));
                }
                HirKind::Empty
                | HirKind::Literal(_)
                | HirKind::Class(_)
                | HirKind::Look(_)
                | HirKind::Repetition(_)
                | HirKind::Concat(_)
                | HirKind::Alternation(_) => {}
            },
            CiScanFrame::Concat(parts) => {
                let Some((part, rest)) = parts.split_first() else {
                    flush_ci_word(&mut cur, best);
                    continue;
                };
                let extended = if let HirKind::Literal(lit) = part.kind() {
                    try_append_ascii_graphic(&lit.0, &mut cur)
                } else {
                    let folded = ci_byte(part);
                    if folded.0 != 0 {
                        if folded.0.is_ascii_alphabetic() {
                            cur.has_alpha = Flag::Raised;
                        }
                        cur.bytes.push(folded.0);
                        Flag::Raised
                    } else {
                        Flag::Lowered
                    }
                };
                if extended == Flag::Raised {
                    if rest.is_empty() {
                        flush_ci_word(&mut cur, best);
                    } else {
                        stack.push(CiScanFrame::Concat(rest));
                    }
                } else {
                    flush_ci_word(&mut cur, best);
                    if !rest.is_empty() {
                        stack.push(CiScanFrame::Concat(rest));
                    }
                    stack.push(CiScanFrame::Node(part));
                }
            }
        }
    }
}

/// Returns whether `bytes` is a selective case-insensitive ASCII screening word.
fn ok_ci_word(bytes: &[u8]) -> Flag {
    if bytes.len() >= 4
        && bytes
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b':'))
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Extracts required case-insensitive ASCII words from `hir` for whole-file screening.
pub(super) fn extract_ci_ascii_words(hir: &Hir) -> CiAsciiWords {
    let mut best = ByteBuf(Vec::new());
    scan_ci_word(hir, &mut best);
    if ok_ci_word(&best.0) == Flag::Raised {
        return CiAsciiWords::Words(vec![ByteBox(best.0.into_boxed_slice())]);
    }
    let inner = unwrap_cap(hir);
    if let HirKind::Alternation(alts) = inner.kind()
        && !alts.is_empty()
        && alts.len() <= 256
    {
        let mut words = Vec::with_capacity(alts.len());
        let mut seen: FxHashSet<Box<[u8]>> = FxHashSet::default();
        let mut sub = ByteBuf(Vec::new());
        for alt in alts {
            sub.0.clear();
            scan_ci_word(alt, &mut sub);
            if ok_ci_word(&sub.0) == Flag::Lowered {
                return CiAsciiWords::Absent;
            }
            if !seen.contains(sub.0.as_slice()) {
                seen.extend([Box::<[u8]>::from(sub.0.as_slice())]);
                words.push(ByteBox(Box::<[u8]>::from(sub.0.as_slice())));
            }
        }
        return CiAsciiWords::Words(words);
    }
    CiAsciiWords::Absent
}

/// Unwraps captures and non-empty repetitions to locate a single Unicode character class.
fn unwrap_char_class(mut hir: &Hir) -> UnicodeClass<'_> {
    loop {
        match hir.kind() {
            HirKind::Capture(cap) => hir = &cap.sub,
            HirKind::Repetition(rep) if rep.min >= 1 => hir = &rep.sub,
            HirKind::Class(Class::Unicode(cu)) => return UnicodeClass::Found(cu),
            HirKind::Empty
            | HirKind::Literal(_)
            | HirKind::Class(Class::Bytes(_))
            | HirKind::Look(_)
            | HirKind::Repetition(_)
            | HirKind::Concat(_)
            | HirKind::Alternation(_) => return UnicodeClass::Absent,
        }
    }
}

/// Continuation frame for iterative `collect_first_bytes`.
enum FirstBytesCont<'a> {
    /// Short-circuit OR over remaining concatenation siblings.
    Concat(&'a [Hir]),
    /// Short-circuit AND over remaining alternation branches.
    Alt(&'a [Hir]),
}

/// State transition for iterative `collect_first_bytes`.
enum FirstBytesWork<'a> {
    /// Evaluate an HIR node and update the 256-bit first-byte mask.
    Eval(&'a Hir),
    /// Return a hit/miss flag to the top continuation.
    Return(Flag),
}

/// Adds all bytes from a byte class into a 256-bit mask.
fn add_byte_class_four_word(cb: &regex_syntax::hir::ClassBytes, mask: &mut [u64; 4]) {
    for range in cb.ranges() {
        set_four_word_range(mask, range.start(), range.end());
    }
}

/// Adds all ASCII bytes and non-ASCII sentinel from a Unicode class into a 256-bit mask.
fn add_unicode_class_four_word(cu: &ClassUnicode, mask: &mut [u64; 4]) {
    for range in cu.ranges() {
        if range.start() <= '\x7f' {
            let hi = u8::try_from(u32::from(range.end()).min(0x7f)).unwrap_or(0x7f);
            let lo = u8::try_from(u32::from(range.start())).unwrap_or(0);
            set_four_word_range(mask, lo, hi);
        }
        if range.end() > '\x7f' {
            mask[2] |= 1;
        }
    }
}

/// Iteratively collects the set of possible first bytes of `root` into a 256-bit mask.
fn collect_first_bytes(root: &Hir, mask: &mut FourWordMask) -> Flag {
    let mut stack: Vec<FirstBytesCont<'_>> = Vec::new();
    let mut current = FirstBytesWork::Eval(root);
    loop {
        match current {
            FirstBytesWork::Eval(hir) => match hir.kind() {
                HirKind::Literal(lit) => {
                    let hit = lit.0.first().is_some_and(|&byte| {
                        set_four_word_bit(&mut mask.0, byte);
                        true
                    });
                    current =
                        FirstBytesWork::Return(if hit { Flag::Raised } else { Flag::Lowered });
                }
                HirKind::Class(Class::Bytes(cb)) => {
                    add_byte_class_four_word(cb, &mut mask.0);
                    current = FirstBytesWork::Return(Flag::Raised);
                }
                HirKind::Class(Class::Unicode(cu)) => {
                    add_unicode_class_four_word(cu, &mut mask.0);
                    current = FirstBytesWork::Return(Flag::Raised);
                }
                HirKind::Capture(cap) => {
                    current = FirstBytesWork::Eval(&cap.sub);
                }
                HirKind::Repetition(rep) if rep.min >= 1 => {
                    current = FirstBytesWork::Eval(&rep.sub);
                }
                HirKind::Concat(parts) => {
                    if let Some((first, rest)) = parts.split_first() {
                        if !rest.is_empty() {
                            stack.push(FirstBytesCont::Concat(rest));
                        }
                        current = FirstBytesWork::Eval(first);
                    } else {
                        current = FirstBytesWork::Return(Flag::Lowered);
                    }
                }
                HirKind::Alternation(alts) => {
                    if let Some((first, rest)) = alts.split_first() {
                        if !rest.is_empty() {
                            stack.push(FirstBytesCont::Alt(rest));
                        }
                        current = FirstBytesWork::Eval(first);
                    } else {
                        current = FirstBytesWork::Return(Flag::Lowered);
                    }
                }
                HirKind::Empty | HirKind::Look(_) | HirKind::Repetition(_) => {
                    current = FirstBytesWork::Return(Flag::Lowered);
                }
            },
            FirstBytesWork::Return(hit) => {
                let Some(cont) = stack.pop() else {
                    return hit;
                };
                match cont {
                    FirstBytesCont::Concat(rest) => {
                        if hit == Flag::Raised {
                            current = FirstBytesWork::Return(Flag::Raised);
                        } else if let Some((next, tail)) = rest.split_first() {
                            if !tail.is_empty() {
                                stack.push(FirstBytesCont::Concat(tail));
                            }
                            current = FirstBytesWork::Eval(next);
                        } else {
                            current = FirstBytesWork::Return(Flag::Lowered);
                        }
                    }
                    FirstBytesCont::Alt(rest) => {
                        if hit == Flag::Lowered {
                            current = FirstBytesWork::Return(Flag::Lowered);
                        } else if let Some((next, tail)) = rest.split_first() {
                            if !tail.is_empty() {
                                stack.push(FirstBytesCont::Alt(tail));
                            }
                            current = FirstBytesWork::Eval(next);
                        } else {
                            current = FirstBytesWork::Return(Flag::Raised);
                        }
                    }
                }
            }
        }
    }
}

/// Appends up to 3 ASCII bytes from `lo..=hi` into `out`, returning `Flag::Lowered` on overflow or non-ASCII.
fn push_small_byte_range(out: &mut [u8; 3], count: &mut usize, lo: u8, hi: u8) -> Flag {
    if hi >= ASCII_LIMIT || hi < lo {
        return Flag::Lowered;
    }
    let span = usize::from(hi - lo) + 1;
    if *count + span > out.len() {
        return Flag::Lowered;
    }
    if let Some(slot) = out.get_mut(*count) {
        *slot = lo;
    }
    if span >= 2
        && let Some(slot) = out.get_mut(*count + 1)
    {
        *slot = lo + 1;
    }
    if span == 3
        && let Some(slot) = out.get_mut(*count + 2)
    {
        *slot = lo + 2;
    }
    *count += span;
    Flag::Raised
}

/// Attempts to lower a single-byte or `<= 3`-byte ASCII class into a fixed inline byte array.
fn try_small_ascii_bytes(hir: &Hir) -> ([u8; 3], u8) {
    let inner = unwrap_cap(hir);
    match inner.kind() {
        HirKind::Literal(lit) => {
            if let [byte] = lit.0.as_ref()
                && *byte < 0x80
            {
                ([*byte, 0, 0], 1)
            } else {
                ([0; 3], 0)
            }
        }
        HirKind::Class(Class::Bytes(cb)) => {
            let mut out = [0_u8; 3];
            let mut count = 0_usize;
            for range in cb.ranges() {
                if push_small_byte_range(&mut out, &mut count, range.start(), range.end())
                    == Flag::Lowered
                {
                    return ([0; 3], 0);
                }
            }
            (out, u8::try_from(count).unwrap_or(0))
        }
        HirKind::Class(Class::Unicode(cu)) => {
            let mut out = [0_u8; 3];
            let mut count = 0_usize;
            for range in cu.ranges() {
                if range.end() > '\x7f' {
                    return ([0; 3], 0);
                }
                let lo = u8::try_from(u32::from(range.start())).unwrap_or(0);
                let hi = u8::try_from(u32::from(range.end())).unwrap_or(0);
                if push_small_byte_range(&mut out, &mut count, lo, hi) == Flag::Lowered {
                    return ([0; 3], 0);
                }
            }
            (out, u8::try_from(count).unwrap_or(0))
        }
        HirKind::Empty
        | HirKind::Look(_)
        | HirKind::Repetition(_)
        | HirKind::Capture(_)
        | HirKind::Concat(_)
        | HirKind::Alternation(_) => ([0; 3], 0),
    }
}

/// Interns a lowercased ASCII screening word into `ci_words` and returns its `ScreenId`.
fn intern_ci_word(word: &ByteBox, ci_words: &mut Vec<ByteBox>) -> ScreenId {
    let lower: Box<[u8]> = word.0.iter().map(u8::to_ascii_lowercase).collect();
    if let Some(pos) = ci_words
        .iter()
        .position(|existing| existing.0.as_ref() == lower.as_ref())
    {
        ScreenId(pos)
    } else {
        let id = ScreenId(ci_words.len());
        ci_words.push(ByteBox(lower));
        id
    }
}

/// Result of attempting to lower a Unicode character class into a fast non-printable screen.
enum CharClassScreen {
    /// Lowered into a `RegexScreenEntry::CharClass`.
    Entry(RegexScreenEntry),
    /// Class matches common ASCII printable/whitespace bytes and cannot use the fast path.
    Fallback,
}

/// Lowers a pure non-printable/non-ASCII Unicode character class into a fast lead-byte screen.
fn try_unicode_char_class_screen(cu: &ClassUnicode) -> CharClassScreen {
    let mut ascii_mask = [0_u64; 2];
    let mut unicode_lead_mask = [0_u64; 2];
    let mut unicode_ranges: Vec<(char, char)> = Vec::new();
    for range in cu.ranges() {
        let (lo, hi) = (range.start(), range.end());
        if lo <= '\x7f' {
            let b_lo = u8::try_from(u32::from(lo)).unwrap_or(0);
            let b_hi = u8::try_from(u32::from(hi.min('\x7f'))).unwrap_or(127);
            set_two_word_range(&mut ascii_mask, b_lo, b_hi);
        }
        if hi > '\x7f' {
            let u_lo = if lo <= '\x7f' { '\u{80}' } else { lo };
            unicode_ranges.push((u_lo, hi));
            let (mut buf_lo, mut buf_hi) = ([0_u8; 4], [0_u8; 4]);
            let lead_lo = u_lo
                .encode_utf8(&mut buf_lo)
                .as_bytes()
                .first()
                .copied()
                .unwrap_or(ASCII_LIMIT);
            let lead_hi = hi
                .encode_utf8(&mut buf_hi)
                .as_bytes()
                .first()
                .copied()
                .unwrap_or(u8::MAX);
            if lead_hi >= ASCII_LIMIT {
                set_two_word_range(
                    &mut unicode_lead_mask,
                    lead_lo.saturating_sub(ASCII_LIMIT),
                    lead_hi - ASCII_LIMIT,
                );
            }
        }
    }
    let common_low: u64 = (1_u64 << b'\t') | (1_u64 << b'\n') | (1_u64 << b'\r') | (!0_u64 << 32);
    if (ascii_mask[0] & common_low) == 0 && ascii_mask[1] == 0 {
        let ctrl: Vec<u8> = (0_u8..32_u8)
            .filter(|&byte| (ascii_mask[0] & (1_u64 << byte)) != 0)
            .collect();
        return CharClassScreen::Entry(RegexScreenEntry::CharClass {
            control_bytes: ctrl.into_boxed_slice(),
            unicode_lead_mask,
            unicode_ranges: unicode_ranges.into_boxed_slice(),
        });
    }
    CharClassScreen::Fallback
}

/// Compiles a `RegexScreenSpec` into a specialized whole-file `RegexScreenEntry`.
pub(super) fn compile_regex_screen_entry(
    spec: &RegexScreenSpec,
    ci_words: &mut Vec<ByteBox>,
) -> Result<RegexScreenEntry, DirectCompileError> {
    let pat = match spec {
        RegexScreenSpec::CiAscii(words) => {
            let ids: Box<[ScreenId]> = words
                .iter()
                .map(|word| intern_ci_word(word, ci_words))
                .collect();
            return Ok(RegexScreenEntry::CiAscii(ids));
        }
        RegexScreenSpec::CiAsciiEscape(words) => {
            let ids: Box<[ScreenId]> = words
                .iter()
                .map(|word| intern_ci_word(word, ci_words))
                .collect();
            return Ok(RegexScreenEntry::CiAsciiEscape(ids));
        }
        RegexScreenSpec::MinLineLen(min_len) => {
            return Ok(RegexScreenEntry::MinLineLen(*min_len));
        }
        RegexScreenSpec::Pattern(pat_text) => pat_text.0.as_ref(),
    };
    let regex = CompiledByteRegex::new(pat)
        .ok()
        .ok_or(DirectCompileError::InvalidRegex)?;
    let Ok(hir) = regex_syntax::parse(pat) else {
        return Ok(RegexScreenEntry::General(regex));
    };
    let (any_bytes, any_len) = try_small_ascii_bytes(&hir);
    if any_len > 0 {
        return Ok(RegexScreenEntry::AnyByte {
            bytes: any_bytes,
            len: any_len,
        });
    }
    if let UnicodeClass::Found(cu) = unwrap_char_class(&hir)
        && let CharClassScreen::Entry(entry) = try_unicode_char_class_screen(cu)
    {
        return Ok(entry);
    }
    let mut mask = FourWordMask([0_u64; 4]);
    if collect_first_bytes(&hir, &mut mask) == Flag::Raised {
        let common_low: u64 =
            (1_u64 << b'\t') | (1_u64 << b'\n') | (1_u64 << b'\r') | (!0_u64 << 32);
        if (mask.0[0] & common_low) == 0 && mask.0[1] == 0 {
            let ctrl: Vec<u8> = (0_u8..32_u8)
                .filter(|&byte| (mask.0[0] & (1_u64 << byte)) != 0)
                .collect();
            let needs_non_ascii = if (mask.0[2] | mask.0[3]) != 0 {
                Flag::Raised
            } else {
                Flag::Lowered
            };
            return Ok(RegexScreenEntry::NonPrintable {
                control_bytes: ctrl.into_boxed_slice(),
                needs_non_ascii,
                regex,
            });
        }
    }
    Ok(RegexScreenEntry::General(regex))
}
