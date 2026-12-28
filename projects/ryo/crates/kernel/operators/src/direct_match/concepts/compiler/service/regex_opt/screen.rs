//! HIR-based pre-parse needle extraction, CI-word scanning, and screen-entry lowering.

use super::super::super::constants::{ASCII_LIMIT, WORD_MASK, WORD_SHIFT};
use super::super::super::types::{ByteBox, RegexScreenSpec, UnicodeClass};
use super::super::classify;
use super::unwrap_cap;
use crate::direct_match::concepts::vm_ir::schema::{CompiledNeedle, RequiredNeedle};
use crate::direct_match::concepts::vm_ir::search::CompiledByteRegex;
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::internal::{RegexScreenEntry, ScreenId};
use regex_syntax::hir::literal::{Extractor, Literal};
use regex_syntax::hir::{Class, ClassBytes, ClassUnicode, Hir, HirKind};
use rustc_hash::FxHashMap;
use ryo_language::Flag;
use std::slice;

/// Retained scratch capacity cap for reusable lowercasing buffers.
const MAX_CI_SCRATCH_BYTES: usize = 256;

/// Reusable emitter for bounded HIR literal needle disjunction groups (`1..=6`).
struct HirNeedleEmitter<'a> {
    /// Destination list of required needle groups.
    out: &'a mut Vec<RequiredNeedle>,
    /// Reusable buffer holding up to 6 compiled needle alternatives.
    scratch: Vec<CompiledNeedle>,
}

impl HirNeedleEmitter<'_> {
    /// Adds a disjunction needle group when `lits` has `1..=6` non-empty HIR literals.
    fn add_nonempty(&mut self, lits: &[Literal]) {
        if lits.is_empty() || lits.len() > 6 {
            return;
        }
        self.scratch.clear();
        self.scratch.shrink_to(6);
        for lit in lits {
            let raw = lit.as_bytes();
            if raw.is_empty() {
                return;
            }
            self.scratch
                .push(CompiledNeedle::from(Box::<[u8]>::from(raw)));
        }
        let boxed: Box<[CompiledNeedle]> = self.scratch.drain(..).collect();
        classify::add_needle(self.out, RequiredNeedle::AnyOf(boxed));
    }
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
    let mut emitter = HirNeedleEmitter {
        out,
        scratch: Vec::with_capacity(6),
    };
    for sub in parts {
        let seq = Extractor::new().extract(sub);
        let Some(lits) = seq.literals() else { continue };
        if let Some(prefix) = seq.longest_common_prefix().filter(|pref| !pref.is_empty()) {
            classify::add_needle(
                emitter.out,
                RequiredNeedle::AnyOf(Box::new([CompiledNeedle::from(Box::<[u8]>::from(prefix))])),
            );
        } else if let Some(suffix) = seq.longest_common_suffix().filter(|suf| !suf.is_empty()) {
            classify::add_needle(
                emitter.out,
                RequiredNeedle::AnyOf(Box::new([CompiledNeedle::from(Box::<[u8]>::from(suffix))])),
            );
        } else {
            emitter.add_nonempty(lits);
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

/// Continuation frame for iterative first-byte collection.
enum FirstBytesCont<'a> {
    /// Short-circuit OR over remaining concatenation siblings.
    Concat(&'a [Hir]),
    /// Short-circuit AND over remaining alternation branches.
    Alt(&'a [Hir]),
}

/// State transition for iterative first-byte collection.
enum FirstBytesWork<'a> {
    /// Evaluate an HIR node and update the 256-bit first-byte mask.
    Eval(&'a Hir),
    /// Return a hit/miss flag to the top continuation.
    Return(Flag),
}

/// Iterative collector populating a 256-bit mask of possible first bytes for an HIR.
struct FirstByteCollector {
    /// 256-bit byte membership mask.
    mask: [u64; 4],
}

impl FirstByteCollector {
    /// Creates an empty 256-bit first-byte collector.
    const fn empty() -> Self {
        Self { mask: [0_u64; 4] }
    }

    /// Adds all bytes from a byte class into `self.mask`.
    fn add_byte_class(&mut self, cb: &ClassBytes) {
        for range in cb.ranges() {
            let lo = range.start();
            let hi = range.end();
            if lo < 64 {
                let hi0 = hi.min(63);
                self.mask[0] |= (u64::MAX >> (63 - (hi0 - lo))) << lo;
            }
            if lo < 128 && hi >= 64 {
                let lo1 = lo.saturating_sub(64);
                let hi1 = hi.min(127) - 64;
                self.mask[1] |= (u64::MAX >> (63 - (hi1 - lo1))) << lo1;
            }
            if lo < 192 && hi >= 128 {
                let lo2 = lo.saturating_sub(128);
                let hi2 = hi.min(191) - 128;
                self.mask[2] |= (u64::MAX >> (63 - (hi2 - lo2))) << lo2;
            }
            if hi >= 192 {
                let lo3 = lo.saturating_sub(192);
                let hi3 = hi - 192;
                self.mask[3] |= (u64::MAX >> (63 - (hi3 - lo3))) << lo3;
            }
        }
    }

    /// Adds all ASCII bytes and non-ASCII sentinel from a Unicode class into `self.mask`.
    fn add_unicode_class(&mut self, cu: &ClassUnicode) {
        for range in cu.ranges() {
            if range.start() <= '\x7f' {
                let hi = u8::try_from(u32::from(range.end()).min(0x7f)).unwrap_or(0x7f);
                let lo = u8::try_from(u32::from(range.start())).unwrap_or(0);
                if lo < 64 {
                    let hi0 = hi.min(63);
                    self.mask[0] |= (u64::MAX >> (63 - (hi0 - lo))) << lo;
                }
                if hi >= 64 {
                    let lo1 = lo.saturating_sub(64);
                    let hi1 = hi - 64;
                    self.mask[1] |= (u64::MAX >> (63 - (hi1 - lo1))) << lo1;
                }
            }
            if range.end() > '\x7f' {
                self.mask[2] |= 1;
            }
        }
    }

    /// Iteratively collects the set of possible first bytes of `root` into `self.mask`.
    fn collect(&mut self, root: &Hir) -> Flag {
        let mut stack: Vec<FirstBytesCont<'_>> = Vec::with_capacity(16);
        let mut current = FirstBytesWork::Eval(root);
        loop {
            match current {
                FirstBytesWork::Eval(hir) => match hir.kind() {
                    HirKind::Literal(lit) => {
                        let hit = if let Some(&byte) = lit.0.first() {
                            if let Some(word) = self.mask.get_mut(usize::from(byte >> WORD_SHIFT)) {
                                *word |= 1_u64 << (byte & WORD_MASK);
                            }
                            Flag::Raised
                        } else {
                            Flag::Lowered
                        };
                        current = FirstBytesWork::Return(hit);
                    }
                    HirKind::Class(Class::Bytes(cb)) => {
                        self.add_byte_class(cb);
                        current = FirstBytesWork::Return(Flag::Raised);
                    }
                    HirKind::Class(Class::Unicode(cu)) => {
                        self.add_unicode_class(cu);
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
}

/// Result of lowering a `<= 3`-byte pure-ASCII class into a 128-bit `FileByteProfile` mask.
enum SmallAsciiMask {
    /// Pattern is not a `1..=3`-byte pure-ASCII literal or class.
    Absent,
    /// Exact 128-bit ASCII byte membership mask.
    Mask([u64; 2]),
}

/// Inline accumulator collecting up to 3 ASCII bytes into a 128-bit mask for `FileByteProfile`.
struct SmallAsciiMaskBuilder {
    /// 128-bit ASCII byte membership mask.
    mask: TwoWordMask,
    /// Number of populated ASCII byte values (`0..=3`).
    count: usize,
}

impl SmallAsciiMaskBuilder {
    /// Creates an empty small ASCII mask accumulator.
    const fn empty() -> Self {
        Self {
            mask: TwoWordMask::empty(),
            count: 0,
        }
    }

    /// Adds up to 3 ASCII bytes from `lo..=hi`, returning `Flag::Lowered` on overflow or non-ASCII.
    fn push_range(&mut self, lo: u8, hi: u8) -> Flag {
        if hi >= ASCII_LIMIT || hi < lo {
            return Flag::Lowered;
        }
        let span = usize::from(hi - lo) + 1;
        if self.count + span > 3 {
            return Flag::Lowered;
        }
        self.mask.set_range(lo, hi);
        self.count += span;
        Flag::Raised
    }
}

/// Attempts to lower a single-byte or `<= 3`-byte ASCII class into a 128-bit `FileByteProfile` mask.
fn try_small_ascii_mask(hir: &Hir) -> SmallAsciiMask {
    let inner = unwrap_cap(hir);
    match inner.kind() {
        HirKind::Literal(lit) => {
            if let [byte] = lit.0.as_ref()
                && *byte < ASCII_LIMIT
            {
                let mut mask = TwoWordMask::empty();
                mask.set_range(*byte, *byte);
                SmallAsciiMask::Mask(mask.0)
            } else {
                SmallAsciiMask::Absent
            }
        }
        HirKind::Class(Class::Bytes(cb)) => {
            let mut acc = SmallAsciiMaskBuilder::empty();
            for range in cb.ranges() {
                if acc.push_range(range.start(), range.end()) == Flag::Lowered {
                    return SmallAsciiMask::Absent;
                }
            }
            if acc.count > 0 {
                SmallAsciiMask::Mask(acc.mask.0)
            } else {
                SmallAsciiMask::Absent
            }
        }
        HirKind::Class(Class::Unicode(cu)) => {
            let mut acc = SmallAsciiMaskBuilder::empty();
            for range in cu.ranges() {
                if range.end() > '\x7f' {
                    return SmallAsciiMask::Absent;
                }
                let lo = u8::try_from(u32::from(range.start())).unwrap_or(0);
                let hi = u8::try_from(u32::from(range.end())).unwrap_or(0);
                if acc.push_range(lo, hi) == Flag::Lowered {
                    return SmallAsciiMask::Absent;
                }
            }
            if acc.count > 0 {
                SmallAsciiMask::Mask(acc.mask.0)
            } else {
                SmallAsciiMask::Absent
            }
        }
        HirKind::Empty
        | HirKind::Look(_)
        | HirKind::Repetition(_)
        | HirKind::Capture(_)
        | HirKind::Concat(_)
        | HirKind::Alternation(_) => SmallAsciiMask::Absent,
    }
}

/// Interner mapping lowercased ASCII screening words to `ScreenId`s in O(1) amortized time.
struct CiWordInterner<'a> {
    /// Shared table of unique lowercased screening words.
    ci_words: &'a mut Vec<ByteBox>,
}

impl CiWordInterner<'_> {
    /// Interns all words in `words` into `self.ci_words` and returns their `ScreenId`s.
    fn intern_all(&mut self, words: &[ByteBox]) -> Box<[ScreenId]> {
        let base_len = self.ci_words.len();
        let mut existing: FxHashMap<&[u8], ScreenId> =
            FxHashMap::with_capacity_and_hasher(base_len, rustc_hash::FxBuildHasher);
        for (idx, word) in self.ci_words.iter().enumerate() {
            existing.extend([(word.0.as_ref(), ScreenId(idx))]);
        }
        let mut added: FxHashMap<Box<[u8]>, usize> =
            FxHashMap::with_capacity_and_hasher(words.len(), rustc_hash::FxBuildHasher);
        let mut new_words: Vec<ByteBox> = Vec::with_capacity(words.len());
        let mut ids = Vec::with_capacity(words.len());
        let mut lower_buf: Vec<u8> = Vec::with_capacity(32);
        for word in words {
            lower_buf.clear();
            lower_buf.shrink_to(MAX_CI_SCRATCH_BYTES);
            lower_buf.extend(word.0.iter().map(u8::to_ascii_lowercase));
            if let Some(&id) = existing.get(lower_buf.as_slice()) {
                ids.push(id);
            } else if let Some(&offset) = added.get(lower_buf.as_slice()) {
                ids.push(ScreenId(base_len + offset));
            } else {
                let offset = new_words.len();
                let key = Box::<[u8]>::from(lower_buf.as_slice());
                let entry = ByteBox(Box::<[u8]>::from(lower_buf.as_slice()));
                added.extend([(key, offset)]);
                new_words.push(entry);
                ids.push(ScreenId(base_len + offset));
            }
        }
        drop(existing);
        drop(added);
        self.ci_words.extend(new_words);
        ids.into_boxed_slice()
    }
}

/// 128-bit two-word range mask helper for Unicode character-class screening.
struct TwoWordMask([u64; 2]);

impl TwoWordMask {
    /// Creates an empty 128-bit mask.
    const fn empty() -> Self {
        Self([0_u64; 2])
    }

    /// Sets every bit in `lo..=hi` (`0..128`) in O(1).
    fn set_range(&mut self, lo: u8, hi: u8) {
        if lo < 64 {
            let hi0 = hi.min(63);
            self.0[0] |= (u64::MAX >> (63 - (hi0 - lo))) << lo;
        }
        if hi >= 64 {
            let lo1 = lo.saturating_sub(64);
            let hi1 = hi - 64;
            self.0[1] |= (u64::MAX >> (63 - (hi1 - lo1))) << lo1;
        }
    }
}

/// Result of attempting to lower a Unicode character class into a fast non-printable screen.
enum CharClassScreen {
    /// Lowered into a `RegexScreenEntry::CharClass`.
    Entry(RegexScreenEntry),
    /// Class matches common ASCII printable/whitespace bytes and cannot use the fast path.
    Fallback,
}

/// Pack low-32-bit ASCII control byte bitmask (`0x00..0x20`) from `low_word`.
fn pack_control_mask(low_word: u64) -> u32 {
    let mut control_mask = 0_u32;
    for byte in 0_u8..32_u8 {
        if (low_word & (1_u64 << byte)) != 0 {
            control_mask |= 1_u32 << byte;
        }
    }
    control_mask
}

/// Lowers a pure non-printable/non-ASCII Unicode character class into a fast lead-byte screen.
fn try_unicode_char_class_screen(cu: &ClassUnicode) -> CharClassScreen {
    let mut ascii_mask = TwoWordMask::empty();
    let mut unicode_lead_mask = TwoWordMask::empty();
    let mut unicode_ranges: Vec<(char, char)> = Vec::with_capacity(cu.ranges().len());
    for range in cu.ranges() {
        let (lo, hi) = (range.start(), range.end());
        if lo <= '\x7f' {
            let b_lo = u8::try_from(u32::from(lo)).unwrap_or(0);
            let b_hi = u8::try_from(u32::from(hi.min('\x7f'))).unwrap_or(127);
            ascii_mask.set_range(b_lo, b_hi);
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
                unicode_lead_mask
                    .set_range(lead_lo.saturating_sub(ASCII_LIMIT), lead_hi - ASCII_LIMIT);
            }
        }
    }
    let common_low: u64 = (1_u64 << b'\t') | (1_u64 << b'\n') | (1_u64 << b'\r') | (!0_u64 << 32);
    if (ascii_mask.0[0] & common_low) == 0 && ascii_mask.0[1] == 0 {
        let control_mask = pack_control_mask(ascii_mask.0[0]);
        return CharClassScreen::Entry(RegexScreenEntry::CharClass {
            control_mask,
            unicode_lead_mask: unicode_lead_mask.0,
            unicode_ranges: unicode_ranges.into_boxed_slice(),
        });
    }
    CharClassScreen::Fallback
}

/// Classification of an unanchored root HIR for whole-file pre-parse screening.
pub(in super::super) enum WholeFileRegexScreen {
    /// Pattern cannot use a fast whole-file pre-parse screen.
    Skip,
    /// Pattern lowers to a specialized non-NFA screen (`AsciiMask`, `CharClass`, or `NonPrintable`).
    Specialized,
    /// Pattern lowers to `RegexScreenEntry::General`, paired with its proven required literal group
    /// hoisted into `LiteralScreen` (`>= 2`-byte Teddy needles or rare 1-byte ASCII bytes).
    GeneralWithLiterals(Box<[Box<[u8]>]>),
}

/// Deduplicates a small list of literal byte slices in deterministic encounter order.
fn collect_unique_literals(lits: &[Literal]) -> Box<[Box<[u8]>]> {
    let mut out: Vec<Box<[u8]>> = Vec::with_capacity(lits.len());
    for lit in lits {
        let raw = lit.as_bytes();
        if !out.iter().any(|existing| existing.as_ref() == raw) {
            out.push(Box::from(raw));
        }
    }
    out.into_boxed_slice()
}

/// Extracts one deduplicated rare ASCII punctuation byte per literal for `FileByteProfile` hoisting.
fn collect_rare_ascii_bytes(lits: &[Literal]) -> Box<[Box<[u8]>]> {
    let mut out: Vec<Box<[u8]>> = Vec::with_capacity(lits.len());
    for lit in lits {
        if let Some(&rare) = lit
            .as_bytes()
            .iter()
            .find(|&&byte| matches!(byte, b'\\' | b'$' | b'@' | b'~' | b'^' | b'`' | b'|'))
            && !out.iter().any(|existing| existing.as_ref() == [rare])
        {
            out.push(Box::new([rare]));
        }
    }
    out.into_boxed_slice()
}

/// Classify `hir` for whole-file pre-parse `RegexScreen` eligibility and hoist required literals
/// for any `General` regex into the unified literal / `FileByteProfile` screen.
///
/// Specialized byte-profile screens (`AsciiMask`, `CharClass`, `NonPrintable`) always qualify.
/// General unanchored regex screens only qualify when `hir::literal::Extractor` extracts a small,
/// selective prefix literal set (or rare ASCII punctuation byte), which is simultaneously hoisted
/// into `LiteralScreen` so `run_literal_screen` skips the `General` NFA scan on non-matching files.
pub(super) fn classify_whole_file_screen(hir: &Hir) -> WholeFileRegexScreen {
    if matches!(try_small_ascii_mask(hir), SmallAsciiMask::Mask(_)) {
        return WholeFileRegexScreen::Specialized;
    }
    if let UnicodeClass::Found(cu) = unwrap_char_class(hir)
        && matches!(try_unicode_char_class_screen(cu), CharClassScreen::Entry(_))
    {
        return WholeFileRegexScreen::Specialized;
    }
    let mut collector = FirstByteCollector::empty();
    if collector.collect(hir) == Flag::Raised {
        let common_low: u64 =
            (1_u64 << b'\t') | (1_u64 << b'\n') | (1_u64 << b'\r') | (!0_u64 << 32);
        if (collector.mask[0] & common_low) == 0 && collector.mask[1] == 0 {
            return WholeFileRegexScreen::Specialized;
        }
    }
    let seq = Extractor::new().extract(hir);
    if let Some(pref) = seq.longest_common_prefix() {
        if pref.len() >= 2 {
            return WholeFileRegexScreen::GeneralWithLiterals(Box::new([Box::from(pref)]));
        }
        if let [rare] = pref
            && matches!(rare, b'\\' | b'$' | b'@' | b'~' | b'^' | b'`' | b'|')
        {
            return WholeFileRegexScreen::GeneralWithLiterals(Box::new([Box::new([*rare])]));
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
            && lits.iter().all(|lit| {
                lit.as_bytes()
                    .iter()
                    .any(|&byte| matches!(byte, b'\\' | b'$' | b'@' | b'~' | b'^' | b'`' | b'|'))
            })
        {
            let words = if lits.iter().all(|lit| lit.as_bytes().len() >= 2) {
                collect_unique_literals(lits)
            } else {
                collect_rare_ascii_bytes(lits)
            };
            if !words.is_empty() {
                return WholeFileRegexScreen::GeneralWithLiterals(words);
            }
        }
    }
    WholeFileRegexScreen::Skip
}

/// Compiles a `RegexScreenSpec` into a specialized whole-file `RegexScreenEntry`.
pub(super) fn compile_regex_screen_entry(
    spec: &RegexScreenSpec,
    ci_words: &mut Vec<ByteBox>,
) -> Result<RegexScreenEntry, DirectCompileError> {
    let pat = match spec {
        RegexScreenSpec::CiAscii(words) => {
            let mut interner = CiWordInterner { ci_words };
            return Ok(RegexScreenEntry::CiAscii(interner.intern_all(words)));
        }
        RegexScreenSpec::CiAsciiEscape(words) => {
            let mut interner = CiWordInterner { ci_words };
            return Ok(RegexScreenEntry::CiAsciiEscape(interner.intern_all(words)));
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
    if let SmallAsciiMask::Mask(mask) = try_small_ascii_mask(&hir) {
        return Ok(RegexScreenEntry::AsciiMask(mask));
    }
    if let UnicodeClass::Found(cu) = unwrap_char_class(&hir)
        && let CharClassScreen::Entry(entry) = try_unicode_char_class_screen(cu)
    {
        return Ok(entry);
    }
    let mut collector = FirstByteCollector::empty();
    if collector.collect(&hir) == Flag::Raised {
        let common_low: u64 =
            (1_u64 << b'\t') | (1_u64 << b'\n') | (1_u64 << b'\r') | (!0_u64 << 32);
        if (collector.mask[0] & common_low) == 0 && collector.mask[1] == 0 {
            let control_mask = pack_control_mask(collector.mask[0]);
            let needs_non_ascii = if (collector.mask[2] | collector.mask[3]) != 0 {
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
