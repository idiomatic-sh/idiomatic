//! HIR-based pre-parse needle extraction, first-byte screening, and screen-entry lowering.

use super::super::types::{ActiveHirSeq, RegexScreenCompileBuf};
use super::search_build;
use super::{classify, regex_opt_ci_words};
use crate::direct_match::concepts::compiler_screening::types::{
    AsciiClassMask, ByteMask256, CharClassScreen, CiInternResult, ControlMask, FirstBytesCont,
    FirstBytesResult, FirstBytesWork, RegexScreenSpec, UnicodeClass, WholeFileRegexScreen,
};
use crate::direct_match::concepts::compiler_shape::constants::{
    ASCII_LIMIT, WORD_MASK, WORD_SHIFT,
};
use crate::direct_match::concepts::compiler_shape::types::{
    ByteBox, CompilerByte, CompilerBytes, CompilerStr, FirstByteMask, WordList,
};
use crate::direct_match::concepts::screen_ir::schema::{RegexScreenEntry, ScreenId};
use crate::direct_match::concepts::vm_ir::schema::{CompiledNeedle, RequiredNeedle};
use crate::direct_match::concepts::vm_search::schema::SingleNeedleBytes;
use crate::direct_match::errors::DirectCompileError;
use regex_syntax::hir::literal::{Extractor, Literal};
use regex_syntax::hir::{Class, ClassBytes, ClassUnicode, Hir, HirKind};
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::{Count, Flag};
use std::collections::{BTreeMap, BTreeSet};
use std::slice;

/// Retained scratch capacity cap for reusable lowercasing buffers.
const MAX_CI_SCRATCH_BYTES: usize = 256;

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
    let mut scratch: Vec<CompiledNeedle> = Vec::with_capacity(6);
    let mut part_idx = 0_usize;
    let mut active_seq = ActiveHirSeq::Idle;
    let mut lit_idx = 0_usize;
    loop {
        if let ActiveHirSeq::Active(seq) = &active_seq {
            let lits = match seq.literals() {
                Some(slice) => slice,
                None => {
                    active_seq = ActiveHirSeq::Idle;
                    continue;
                }
            };
            if let Some(lit) = lits.get(lit_idx) {
                let raw = lit.as_bytes();
                if raw.is_empty() {
                    active_seq = ActiveHirSeq::Idle;
                } else {
                    scratch.push(search_build::build_compiled_needle(SingleNeedleBytes(raw)));
                    lit_idx += 1;
                }
            } else {
                let boxed: Box<[CompiledNeedle]> = scratch.drain(..).collect();
                classify::add_needle(out, RequiredNeedle::AnyOf(boxed));
                active_seq = ActiveHirSeq::Idle;
            }
            continue;
        }
        let Some(sub) = parts.get(part_idx) else {
            break;
        };
        part_idx += 1;
        let seq = Extractor::new().extract(sub);
        let Some(lits) = seq.literals() else { continue };
        if let Some(prefix) = seq.longest_common_prefix().filter(|pref| !pref.is_empty()) {
            classify::add_needle(
                out,
                RequiredNeedle::AnyOf(Box::new([search_build::build_compiled_needle(
                    SingleNeedleBytes(prefix),
                )])),
            );
        } else if let Some(suffix) = seq.longest_common_suffix().filter(|suf| !suf.is_empty()) {
            classify::add_needle(
                out,
                RequiredNeedle::AnyOf(Box::new([search_build::build_compiled_needle(
                    SingleNeedleBytes(suffix),
                )])),
            );
        } else if !lits.is_empty() && lits.len() <= 6 {
            scratch.clear();
            scratch.shrink_to(6);
            lit_idx = 0;
            active_seq = ActiveHirSeq::Active(seq);
        } else {
            // Bounded disjunction cap exceeded or empty literal sequence.
        }
    }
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

/// Returns `mask` with every ASCII bit in `lo..=hi` (`0..128`) set in O(1).
const fn with_ascii_range(
    mut mask: FirstByteMask,
    lo: CompilerByte,
    hi: CompilerByte,
) -> FirstByteMask {
    if lo.0 < 64 {
        let hi0 = if hi.0 < 63 { hi.0 } else { 63 };
        mask.0[0] |= (u64::MAX >> (63 - (hi0 - lo.0))) << lo.0;
    }
    if hi.0 >= 64 {
        let lo1 = lo.0.saturating_sub(64);
        let hi1 = hi.0 - 64;
        mask.0[1] |= (u64::MAX >> (63 - (hi1 - lo1))) << lo1;
    }
    mask
}

/// Adds all bytes from a byte class into `mask` and returns the updated 256-bit mask.
fn merge_byte_class(mut mask: ByteMask256, cb: &ClassBytes) -> ByteMask256 {
    for range in cb.ranges() {
        let lo = range.start();
        let hi = range.end();
        if lo < 64 {
            let hi0 = hi.min(63);
            mask.0[0] |= (u64::MAX >> (63 - (hi0 - lo))) << lo;
        }
        if lo < 128 && hi >= 64 {
            let lo1 = lo.saturating_sub(64);
            let hi1 = hi.min(127) - 64;
            mask.0[1] |= (u64::MAX >> (63 - (hi1 - lo1))) << lo1;
        }
        if lo < 192 && hi >= 128 {
            let lo2 = lo.saturating_sub(128);
            let hi2 = hi.min(191) - 128;
            mask.0[2] |= (u64::MAX >> (63 - (hi2 - lo2))) << lo2;
        }
        if hi >= 192 {
            let lo3 = lo.saturating_sub(192);
            let hi3 = hi - 192;
            mask.0[3] |= (u64::MAX >> (63 - (hi3 - lo3))) << lo3;
        }
    }
    mask
}

/// Adds all ASCII bytes and non-ASCII sentinel from a Unicode class into `mask`.
fn merge_unicode_class(mut mask: ByteMask256, cu: &ClassUnicode) -> ByteMask256 {
    for range in cu.ranges() {
        if range.start() <= '\x7f'
            && let (Ok(lo), Ok(hi)) = (
                u8::try_from(u32::from(range.start())),
                u8::try_from(u32::from(range.end()).min(0x7f)),
            )
        {
            if lo < 64 {
                let hi0 = hi.min(63);
                mask.0[0] |= (u64::MAX >> (63 - (hi0 - lo))) << lo;
            }
            if hi >= 64 {
                let lo1 = lo.saturating_sub(64);
                let hi1 = hi - 64;
                mask.0[1] |= (u64::MAX >> (63 - (hi1 - lo1))) << lo1;
            }
        }
        if range.end() > '\x7f' {
            mask.0[2] |= 1;
        }
    }
    mask
}

/// Iteratively collects the set of possible first bytes of `root`.
fn collect_first_bytes(root: &Hir) -> FirstBytesResult {
    let mut mask = ByteMask256([0_u64; 4]);
    let mut stack: Vec<FirstBytesCont<'_>> = Vec::with_capacity(16);
    let mut current = FirstBytesWork::Eval(root);
    loop {
        match current {
            FirstBytesWork::Eval(hir) => match hir.kind() {
                HirKind::Literal(lit) => {
                    let hit = if let Some(&byte) = lit.0.first() {
                        if let Some(word) = mask.0.get_mut(usize::from(byte >> WORD_SHIFT)) {
                            *word |= 1_u64 << (byte & WORD_MASK);
                        }
                        Flag::Raised
                    } else {
                        Flag::Lowered
                    };
                    current = FirstBytesWork::Return(hit);
                }
                HirKind::Class(Class::Bytes(cb)) => {
                    mask = merge_byte_class(mask, cb);
                    current = FirstBytesWork::Return(Flag::Raised);
                }
                HirKind::Class(Class::Unicode(cu)) => {
                    mask = merge_unicode_class(mask, cu);
                    current = FirstBytesWork::Return(Flag::Raised);
                }
                HirKind::Capture(cap) => current = FirstBytesWork::Eval(&cap.sub),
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
                    return FirstBytesResult { hit, mask };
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

/// Checks whether adding ASCII byte range `lo..=hi` keeps total populated bytes within `<= 3`.
fn can_add_small_range(count: Count, lo: CompilerByte, hi: CompilerByte) -> Flag {
    if hi.0 >= ASCII_LIMIT || hi.0 < lo.0 {
        return Flag::Lowered;
    }
    let span = usize::from(hi.0 - lo.0) + 1;
    if count.0 + span <= 3 {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Attempts to lower a single-byte or `<= 3`-byte ASCII class into a 128-bit `FileByteProfile` mask.
fn try_small_ascii_mask(hir: &Hir) -> AsciiClassMask {
    let inner = regex_opt_ci_words::unwrap_cap(hir);
    match inner.kind() {
        HirKind::Literal(lit) => {
            if let [byte] = lit.0.as_ref()
                && *byte < ASCII_LIMIT
            {
                let b = CompilerByte(*byte);
                AsciiClassMask::Mask(with_ascii_range(FirstByteMask([0, 0]), b, b))
            } else {
                AsciiClassMask::Absent
            }
        }
        HirKind::Class(Class::Bytes(cb)) => {
            let mut mask = FirstByteMask([0, 0]);
            let mut count = Count(0);
            for range in cb.ranges() {
                let lo = CompilerByte(range.start());
                let hi = CompilerByte(range.end());
                if can_add_small_range(count, lo, hi) == Flag::Lowered {
                    return AsciiClassMask::Absent;
                }
                mask = with_ascii_range(mask, lo, hi);
                count.0 += usize::from(hi.0 - lo.0) + 1;
            }
            if count.0 > 0 {
                AsciiClassMask::Mask(mask)
            } else {
                AsciiClassMask::Absent
            }
        }
        HirKind::Class(Class::Unicode(cu)) => {
            let mut mask = FirstByteMask([0, 0]);
            let mut count = Count(0);
            for range in cu.ranges() {
                if range.end() > '\x7f' {
                    return AsciiClassMask::Absent;
                }
                let (Ok(lo_b), Ok(hi_b)) = (
                    u8::try_from(u32::from(range.start())),
                    u8::try_from(u32::from(range.end())),
                ) else {
                    return AsciiClassMask::Absent;
                };
                let lo = CompilerByte(lo_b);
                let hi = CompilerByte(hi_b);
                if can_add_small_range(count, lo, hi) == Flag::Lowered {
                    return AsciiClassMask::Absent;
                }
                mask = with_ascii_range(mask, lo, hi);
                count.0 += usize::from(hi.0 - lo.0) + 1;
            }
            if count.0 > 0 {
                AsciiClassMask::Mask(mask)
            } else {
                AsciiClassMask::Absent
            }
        }
        HirKind::Empty
        | HirKind::Look(_)
        | HirKind::Repetition(_)
        | HirKind::Capture(_)
        | HirKind::Concat(_)
        | HirKind::Alternation(_) => AsciiClassMask::Absent,
    }
}

/// Computes newly interned lowercased words and assigned `ScreenId`s against `existing_words`.
fn intern_ci_words(existing_words: &[ByteBox], words: &[ByteBox]) -> CiInternResult {
    let base_len = existing_words.len();
    let mut existing: BTreeMap<CompilerBytes<'_>, ScreenId> = BTreeMap::new();
    for (idx, word) in existing_words.iter().enumerate() {
        existing.extend([(CompilerBytes(word.0.as_ref()), ScreenId(idx))]);
    }
    let mut added: FxHashMap<ByteBox, Count> =
        FxHashMap::with_capacity_and_hasher(words.len(), FxBuildHasher);
    let mut new_words: Vec<ByteBox> = Vec::with_capacity(words.len());
    let mut ids = Vec::with_capacity(words.len());
    let mut lower_buf: Vec<u8> = Vec::with_capacity(32);
    for word in words {
        lower_buf.clear();
        lower_buf.shrink_to(MAX_CI_SCRATCH_BYTES);
        lower_buf.extend(word.0.iter().map(|&byte| {
            if byte.is_ascii_uppercase() {
                byte + 32
            } else {
                byte
            }
        }));
        if let Some(&id) = existing.get(&CompilerBytes(lower_buf.as_slice())) {
            ids.push(id);
        } else {
            let key = ByteBox(Box::<[u8]>::from(lower_buf.as_slice()));
            if let Some(&offset) = added.get(&key) {
                ids.push(ScreenId(base_len + offset.0));
            } else {
                let offset = new_words.len();
                let entry = ByteBox(Box::<[u8]>::from(lower_buf.as_slice()));
                added.extend([(key, Count(offset))]);
                new_words.push(entry);
                ids.push(ScreenId(base_len + offset));
            }
        }
    }
    CiInternResult {
        new_words,
        ids: ids.into_boxed_slice(),
    }
}

/// Packs low-32-bit ASCII control byte bitmask (`0x00..0x20`) from `mask.0[0]`.
fn pack_control_mask(mask: FirstByteMask) -> ControlMask {
    let low_word = mask.0[0];
    let mut control_mask = 0_u32;
    for byte in 0_u8..32_u8 {
        if (low_word & (1_u64 << byte)) != 0 {
            control_mask |= 1_u32 << byte;
        }
    }
    ControlMask(control_mask)
}

/// Lowers a pure non-printable/non-ASCII Unicode character class into a fast lead-byte screen.
fn try_unicode_char_class_screen(cu: &ClassUnicode) -> CharClassScreen {
    let mut ascii_mask = FirstByteMask([0, 0]);
    let mut unicode_lead_mask = FirstByteMask([0, 0]);
    let mut unicode_ranges: Vec<(char, char)> = Vec::with_capacity(cu.ranges().len());
    for range in cu.ranges() {
        let (lo, hi) = (range.start(), range.end());
        if lo <= '\x7f'
            && let (Ok(b_lo), Ok(b_hi)) = (
                u8::try_from(u32::from(lo)),
                u8::try_from(u32::from(hi.min('\x7f'))),
            )
        {
            ascii_mask = with_ascii_range(ascii_mask, CompilerByte(b_lo), CompilerByte(b_hi));
        }
        if hi > '\x7f' {
            let u_lo = if lo <= '\x7f' { '\u{80}' } else { lo };
            unicode_ranges.push((u_lo, hi));
            let (mut buf_lo, mut buf_hi) = ([0_u8; 4], [0_u8; 4]);
            if let (Some(&lead_lo), Some(&lead_hi)) = (
                u_lo.encode_utf8(&mut buf_lo).as_bytes().first(),
                hi.encode_utf8(&mut buf_hi).as_bytes().first(),
            ) && lead_hi >= ASCII_LIMIT
            {
                unicode_lead_mask = with_ascii_range(
                    unicode_lead_mask,
                    CompilerByte(lead_lo.saturating_sub(ASCII_LIMIT)),
                    CompilerByte(lead_hi - ASCII_LIMIT),
                );
            }
        }
    }
    let common_low: u64 = (1_u64 << b'\t') | (1_u64 << b'\n') | (1_u64 << b'\r') | (!0_u64 << 32);
    if (ascii_mask.0[0] & common_low) == 0 && ascii_mask.0[1] == 0 {
        let control_mask = pack_control_mask(ascii_mask).0;
        return CharClassScreen::Entry(RegexScreenEntry::CharClass {
            control_mask,
            unicode_lead_mask: unicode_lead_mask.0,
            unicode_ranges: unicode_ranges.into_boxed_slice(),
        });
    }
    CharClassScreen::NotSpecialized
}

/// Returns whether `byte` is one of the rare ASCII punctuation bytes safe for single-byte hoisting.
const fn is_rare_punct_byte(byte: CompilerByte) -> Flag {
    if matches!(byte.0, b'\\' | b'$' | b'@' | b'~' | b'^' | b'`' | b'|') {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Returns whether `bytes` contains at least one rare ASCII punctuation byte.
fn bytes_has_rare_punct(bytes: CompilerBytes<'_>) -> Flag {
    for &byte in bytes.0 {
        if is_rare_punct_byte(CompilerByte(byte)) == Flag::Raised {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Deduplicates a small list of literal byte slices in deterministic encounter order.
fn collect_unique_literals(lits: &[Literal]) -> WordList {
    let mut seen: BTreeSet<CompilerBytes<'_>> = BTreeSet::new();
    let mut out: Vec<Box<[u8]>> = Vec::with_capacity(lits.len());
    for lit in lits {
        let raw = lit.as_bytes();
        if seen.insert(CompilerBytes(raw)) {
            out.push(Box::from(raw));
        }
    }
    WordList(out.into_boxed_slice())
}

/// Extracts one deduplicated rare ASCII punctuation byte per literal for `FileByteProfile` hoisting.
fn collect_rare_ascii_bytes(lits: &[Literal]) -> WordList {
    let mut seen = [0_u64; 2];
    let mut out: Vec<Box<[u8]>> = Vec::with_capacity(lits.len());
    let mut lit_idx = 0_usize;
    let mut byte_idx = 0_usize;
    while let Some(lit) = lits.get(lit_idx) {
        if let Some(&byte) = lit.as_bytes().get(byte_idx) {
            if is_rare_punct_byte(CompilerByte(byte)) == Flag::Raised {
                let word_idx = usize::from(byte >> WORD_SHIFT);
                let bit = 1_u64 << (byte & WORD_MASK);
                if let Some(word) = seen.get_mut(word_idx)
                    && (*word & bit) == 0
                {
                    *word |= bit;
                    out.push(Box::new([byte]));
                }
                lit_idx += 1;
                byte_idx = 0;
            } else {
                byte_idx += 1;
            }
        } else {
            lit_idx += 1;
            byte_idx = 0;
        }
    }
    WordList(out.into_boxed_slice())
}

/// Classify `hir` for whole-file pre-parse `RegexScreen` eligibility and hoist required literals.
pub(super) fn classify_whole_file_screen(hir: &Hir) -> WholeFileRegexScreen {
    if matches!(try_small_ascii_mask(hir), AsciiClassMask::Mask(_)) {
        return WholeFileRegexScreen::Specialized;
    }
    if let UnicodeClass::Found(cu) = unwrap_char_class(hir)
        && matches!(try_unicode_char_class_screen(cu), CharClassScreen::Entry(_))
    {
        return WholeFileRegexScreen::Specialized;
    }
    let first_bytes = collect_first_bytes(hir);
    if first_bytes.hit == Flag::Raised {
        let common_low: u64 =
            (1_u64 << b'\t') | (1_u64 << b'\n') | (1_u64 << b'\r') | (!0_u64 << 32);
        if (first_bytes.mask.0[0] & common_low) == 0 && first_bytes.mask.0[1] == 0 {
            return WholeFileRegexScreen::Specialized;
        }
    }
    let seq = Extractor::new().extract(hir);
    if let Some(pref) = seq.longest_common_prefix() {
        if pref.len() >= 2 {
            return WholeFileRegexScreen::GeneralWithLiterals(WordList(Box::new([Box::from(
                pref,
            )])));
        }
        if let [rare] = pref
            && is_rare_punct_byte(CompilerByte(*rare)) == Flag::Raised
        {
            return WholeFileRegexScreen::GeneralWithLiterals(WordList(Box::new([Box::new([
                *rare,
            ])])));
        }
    }
    if let Some(lits) = seq.literals()
        && !lits.is_empty()
    {
        let len = lits.len();
        if (len <= 8 && lits.iter().all(|lit| lit.as_bytes().len() >= 2))
            || (len <= 16 && lits.iter().all(|lit| lit.as_bytes().len() >= 3))
        {
            return WholeFileRegexScreen::GeneralWithLiterals(collect_unique_literals(lits));
        }
        if len <= 4
            && lits
                .iter()
                .all(|lit| bytes_has_rare_punct(CompilerBytes(lit.as_bytes())) == Flag::Raised)
        {
            let words = if lits.iter().all(|lit| lit.as_bytes().len() >= 2) {
                collect_unique_literals(lits)
            } else {
                collect_rare_ascii_bytes(lits)
            };
            if !words.0.is_empty() {
                return WholeFileRegexScreen::GeneralWithLiterals(words);
            }
        }
    }
    WholeFileRegexScreen::Skip
}

/// Compiles a `RegexScreenSpec` into a specialized whole-file `RegexScreenEntry`.
pub(super) fn compile_regex_screen_entry(
    spec: &RegexScreenSpec,
    buf: &mut RegexScreenCompileBuf<'_>,
) -> Result<RegexScreenEntry, DirectCompileError> {
    let pat = match spec {
        RegexScreenSpec::CiAscii(words) => {
            let res = intern_ci_words(buf.ci_words, words);
            buf.ci_words.extend(res.new_words);
            return Ok(RegexScreenEntry::CiAscii(res.ids));
        }
        RegexScreenSpec::CiAsciiEscape(words) => {
            let res = intern_ci_words(buf.ci_words, words);
            buf.ci_words.extend(res.new_words);
            return Ok(RegexScreenEntry::CiAsciiEscape(res.ids));
        }
        RegexScreenSpec::MinLineLen(min_len) => {
            return Ok(RegexScreenEntry::MinLineLen(*min_len));
        }
        RegexScreenSpec::Pattern(pat_text) => pat_text.0.as_ref(),
    };
    let Ok(hir) = regex_syntax::parse(pat) else {
        let regex = buf.cache.compile_raw(CompilerStr(pat))?;
        return Ok(RegexScreenEntry::General(regex));
    };
    if let AsciiClassMask::Mask(mask) = try_small_ascii_mask(&hir) {
        return Ok(RegexScreenEntry::AsciiMask(mask.0));
    }
    if let UnicodeClass::Found(cu) = unwrap_char_class(&hir)
        && let CharClassScreen::Entry(entry) = try_unicode_char_class_screen(cu)
    {
        return Ok(entry);
    }
    let regex = buf.cache.compile_raw(CompilerStr(pat))?;
    let first_bytes = collect_first_bytes(&hir);
    if first_bytes.hit == Flag::Raised {
        let common_low: u64 =
            (1_u64 << b'\t') | (1_u64 << b'\n') | (1_u64 << b'\r') | (!0_u64 << 32);
        if (first_bytes.mask.0[0] & common_low) == 0 && first_bytes.mask.0[1] == 0 {
            let control_mask = pack_control_mask(FirstByteMask([first_bytes.mask.0[0], 0])).0;
            let needs_non_ascii = if (first_bytes.mask.0[2] | first_bytes.mask.0[3]) != 0 {
                Flag::Raised
            } else {
                Flag::Lowered
            };
            return Ok(RegexScreenEntry::NonPrintable {
                control_mask,
                needs_non_ascii,
                regex,
            });
        }
    }
    Ok(RegexScreenEntry::General(regex))
}
