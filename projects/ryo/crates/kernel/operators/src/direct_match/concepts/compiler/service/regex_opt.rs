//! HIR-based regex lowering into fast prefix/suffix/class matchers and screen entries.

mod ci_words;
mod first_bytes;
mod screen;

use self::first_bytes::anchored_first_bytes_hir;
use super::super::constants::{ASCII_LIMIT, WORD_MASK, WORD_SHIFT};
use super::super::types::{ByteBox, CiAsciiWords, CompilerStr, ExactRegexPick, RegexScreenSpec};
use crate::direct_match::concepts::vm_ir::schema::{
    AnyAsciiOrWordsData, CompiledRegex, FullRegexData, PrefixAsciiClassData, RequiredNeedle,
    StartsWithOneOfData,
};
use crate::direct_match::concepts::vm_ir::search::CompiledByteRegex;
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::internal::RegexScreenEntry;
use regex_syntax::hir::{Class, Hir, HirKind, Look};
use ryo_language::Flag;

/// Extracts required literal needles from `hir` and appends them into `out`.
#[inline]
pub(super) fn extract_hir_needles(hir: &Hir, out: &mut Vec<RequiredNeedle>) {
    screen::extract_hir_needles(hir, out);
}

/// Extracts required case-insensitive ASCII words from `hir` for whole-file screening.
#[inline]
pub(super) fn extract_ci_ascii_words(hir: &Hir) -> CiAsciiWords {
    ci_words::extract_ci_ascii_words(hir)
}

pub(super) use self::screen::WholeFileRegexScreen;

/// Classifies an unanchored HIR for whole-file pre-parse `RegexScreen` eligibility and literal hoisting.
#[inline]
pub(super) fn classify_whole_file_screen(hir: &Hir) -> WholeFileRegexScreen {
    screen::classify_whole_file_screen(hir)
}

/// Compiles a `RegexScreenSpec` into a specialized whole-file `RegexScreenEntry`.
#[inline]
pub(super) fn compile_regex_screen_entry(
    spec: &RegexScreenSpec,
    ci_words: &mut Vec<ByteBox>,
) -> Result<RegexScreenEntry, DirectCompileError> {
    screen::compile_regex_screen_entry(spec, ci_words)
}

/// Mutable 128-bit ASCII byte bitmask builder.
struct AsciiMask([u64; 2]);

impl AsciiMask {
    /// Sets the bit corresponding to an ASCII byte.
    fn set_bit(&mut self, byte: u8) {
        if let Some(word) = self.0.get_mut(usize::from(byte >> WORD_SHIFT)) {
            *word |= 1_u64 << (byte & WORD_MASK);
        }
    }
}

/// Borrowed literal alternatives extracted from an HIR node without cloning.
enum LitAltSlices<'a> {
    /// Expression is not a bounded literal alternation.
    Absent,
    /// Borrowed literal byte slices from the HIR.
    Alts(Vec<&'a [u8]>),
}

/// Strips outer capturing-group wrappers from `hir`.
pub(super) fn unwrap_cap(mut hir: &Hir) -> &Hir {
    while let HirKind::Capture(cap) = hir.kind() {
        hir = &cap.sub;
    }
    hir
}

/// Extracts up to `max_alts` borrowed literal alternatives from `hir`.
fn extract_lit_alts_capped(hir: &Hir, max_alts: usize) -> LitAltSlices<'_> {
    let inner = unwrap_cap(hir);
    match inner.kind() {
        HirKind::Literal(lit) => LitAltSlices::Alts(vec![lit.0.as_ref()]),
        HirKind::Alternation(alts) if !alts.is_empty() && alts.len() <= max_alts => {
            let mut out = Vec::with_capacity(alts.len());
            for alt in alts {
                if let HirKind::Literal(lit) = unwrap_cap(alt).kind() {
                    out.push(lit.0.as_ref());
                } else {
                    return LitAltSlices::Absent;
                }
            }
            LitAltSlices::Alts(out)
        }
        HirKind::Empty
        | HirKind::Class(_)
        | HirKind::Look(_)
        | HirKind::Repetition(_)
        | HirKind::Capture(_)
        | HirKind::Concat(_)
        | HirKind::Alternation(_) => LitAltSlices::Absent,
    }
}

/// Result of extracting a pure-ASCII character class bitmask from an HIR node.
enum AsciiClassMask {
    /// Node is not a pure-ASCII character class.
    Absent,
    /// Extracted 128-bit ASCII membership bitmask.
    Mask([u64; 2]),
}

/// Extracts a 128-bit ASCII character class mask in a single pass if `hir` is a pure-ASCII class.
fn ascii_class_mask(hir: &Hir) -> AsciiClassMask {
    match unwrap_cap(hir).kind() {
        HirKind::Class(Class::Bytes(cb)) => {
            let mut mask = [0_u64; 2];
            for range in cb.ranges() {
                let lo = range.start();
                let hi = range.end();
                if hi >= ASCII_LIMIT {
                    return AsciiClassMask::Absent;
                }
                if lo < 64 {
                    let hi0 = hi.min(63);
                    let width = u32::from(hi0 - lo) + 1;
                    mask[0] |= (u64::MAX >> (64 - width)) << u32::from(lo);
                }
                if hi >= 64 {
                    let lo1 = lo.saturating_sub(64);
                    let hi1 = hi - 64;
                    let width = u32::from(hi1 - lo1) + 1;
                    mask[1] |= (u64::MAX >> (64 - width)) << u32::from(lo1);
                }
            }
            AsciiClassMask::Mask(mask)
        }
        HirKind::Class(Class::Unicode(cu)) => {
            let mut mask = [0_u64; 2];
            for range in cu.ranges() {
                if range.end() > '\x7f' {
                    return AsciiClassMask::Absent;
                }
                let lo = u8::try_from(u32::from(range.start())).unwrap_or(0);
                let hi = u8::try_from(u32::from(range.end())).unwrap_or(127);
                if lo < 64 {
                    let hi0 = hi.min(63);
                    let width = u32::from(hi0 - lo) + 1;
                    mask[0] |= (u64::MAX >> (64 - width)) << u32::from(lo);
                }
                if hi >= 64 {
                    let lo1 = lo.saturating_sub(64);
                    let hi1 = hi - 64;
                    let width = u32::from(hi1 - lo1) + 1;
                    mask[1] |= (u64::MAX >> (64 - width)) << u32::from(lo1);
                }
            }
            AsciiClassMask::Mask(mask)
        }
        HirKind::Empty
        | HirKind::Literal(_)
        | HirKind::Look(_)
        | HirKind::Repetition(_)
        | HirKind::Capture(_)
        | HirKind::Concat(_)
        | HirKind::Alternation(_) => AsciiClassMask::Absent,
    }
}

/// Attempts to lower a start-anchored literal alternation into `CompiledRegex::StartsWithOneOf`.
fn try_starts_with_one_of(rest: &[Hir]) -> ExactRegexPick {
    let (alts, suffix): (Vec<&[u8]>, &[u8]) = match rest {
        [only] => {
            let LitAltSlices::Alts(alts) = extract_lit_alts_capped(only, 32) else {
                return ExactRegexPick::Absent;
            };
            (alts, &[])
        }
        [alt, suf] => {
            let LitAltSlices::Alts(alts) = extract_lit_alts_capped(alt, 32) else {
                return ExactRegexPick::Absent;
            };
            let HirKind::Literal(lit) = unwrap_cap(suf).kind() else {
                return ExactRegexPick::Absent;
            };
            (alts, lit.0.as_ref())
        }
        _ => return ExactRegexPick::Absent,
    };
    if alts.len() < 2 {
        return ExactRegexPick::Absent;
    }
    let mut prefixes = Vec::with_capacity(alts.len());
    let mut combined = Vec::new();
    let mut first_byte = AsciiMask([0_u64; 2]);
    let mut all_ascii = Flag::Raised;
    let mut min_len = usize::MAX;
    for alt in alts {
        combined.clear();
        combined.extend_from_slice(alt);
        combined.extend_from_slice(suffix);
        min_len = min_len.min(combined.len());
        match combined.first().copied() {
            Some(byte) if byte < ASCII_LIMIT => first_byte.set_bit(byte),
            _ => all_ascii = Flag::Lowered,
        }
        prefixes.push(Box::<[u8]>::from(combined.as_slice()));
    }
    ExactRegexPick::Fast(CompiledRegex::StartsWithOneOf(Box::new(
        StartsWithOneOfData {
            prefixes: prefixes.into_boxed_slice(),
            first_byte: if all_ascii == Flag::Raised {
                first_byte.0
            } else {
                [u64::MAX; 2]
            },
            has_first_byte: all_ascii,
            min_len: if min_len == usize::MAX { 0 } else { min_len },
        },
    )))
}

/// Attempts to lower a `^...$` anchored expression into `ExactOneOf` or `SingleByteClass`.
fn compile_exact_anchored(inner: &Hir) -> ExactRegexPick {
    if let LitAltSlices::Alts(alts) = extract_lit_alts_capped(inner, 16) {
        let raw: Box<[Box<[u8]>]> = alts.into_iter().map(Box::<[u8]>::from).collect();
        return ExactRegexPick::Fast(CompiledRegex::ExactOneOf(raw));
    }
    if let AsciiClassMask::Mask(mask) = ascii_class_mask(inner) {
        return ExactRegexPick::Fast(CompiledRegex::SingleByteClass(mask));
    }
    ExactRegexPick::Absent
}

/// Attempts to lower `^prefix[class]{min,}$` into `CompiledRegex::PrefixAsciiClass`.
fn try_prefix_ascii_class(parts: &[Hir]) -> ExactRegexPick {
    let (prefix, rep_hir) = match parts {
        [rep] => (Box::<[u8]>::default(), rep),
        [lit, rep] => {
            let HirKind::Literal(lit_bytes) = unwrap_cap(lit).kind() else {
                return ExactRegexPick::Absent;
            };
            (lit_bytes.0.clone(), rep)
        }
        _ => return ExactRegexPick::Absent,
    };
    let HirKind::Repetition(rep) = unwrap_cap(rep_hir).kind() else {
        return ExactRegexPick::Absent;
    };
    if rep.max.is_some() {
        return ExactRegexPick::Absent;
    }
    let Ok(min_rep) = u8::try_from(rep.min) else {
        return ExactRegexPick::Absent;
    };
    let AsciiClassMask::Mask(class) = ascii_class_mask(&rep.sub) else {
        return ExactRegexPick::Absent;
    };
    ExactRegexPick::Fast(CompiledRegex::PrefixAsciiClass(Box::new(
        PrefixAsciiClassData {
            prefix,
            class,
            min_rep,
        },
    )))
}

/// Attempts to lower an unanchored ASCII class or small literal alternation into `AnyAsciiOrWords`.
fn try_any_ascii_or_words(hir: &Hir) -> ExactRegexPick {
    let inner = unwrap_cap(hir);
    if let AsciiClassMask::Mask(mask) = ascii_class_mask(inner) {
        return ExactRegexPick::Fast(CompiledRegex::AnyAsciiOrWords(Box::new(
            AnyAsciiOrWordsData {
                mask,
                words: Box::default(),
            },
        )));
    }
    let HirKind::Alternation(alts) = inner.kind() else {
        return ExactRegexPick::Absent;
    };
    if alts.is_empty() || alts.len() > 16 {
        return ExactRegexPick::Absent;
    }
    let mut mask = AsciiMask([0_u64; 2]);
    let mut words: Vec<&[u8]> = Vec::with_capacity(alts.len());
    for alt in alts {
        let sub = unwrap_cap(alt);
        if let AsciiClassMask::Mask(sub_mask) = ascii_class_mask(sub) {
            mask.0[0] |= sub_mask[0];
            mask.0[1] |= sub_mask[1];
        } else if let HirKind::Literal(lit) = sub.kind() {
            if lit.0.is_empty() {
                return ExactRegexPick::Absent;
            }
            if let [byte] = lit.0.as_ref()
                && *byte < ASCII_LIMIT
            {
                mask.set_bit(*byte);
            } else {
                words.push(lit.0.as_ref());
            }
        } else {
            return ExactRegexPick::Absent;
        }
    }
    if mask.0 == [0, 0] && words.is_empty() {
        return ExactRegexPick::Absent;
    }
    let boxed_words: Box<[Box<[u8]>]> = words.into_iter().map(Box::<[u8]>::from).collect();
    ExactRegexPick::Fast(CompiledRegex::AnyAsciiOrWords(Box::new(
        AnyAsciiOrWordsData {
            mask: mask.0,
            words: boxed_words,
        },
    )))
}

/// Compiles a regex pattern string into the fastest specialized `CompiledRegex` variant.
pub(super) fn compile_compiled_regex(
    pat: CompilerStr<'_>,
) -> Result<CompiledRegex, DirectCompileError> {
    if let Ok(hir) = regex_syntax::parse(pat.0) {
        let min_len = hir.properties().minimum_len().unwrap_or(0);
        if let ExactRegexPick::Fast(fast) = try_any_ascii_or_words(&hir) {
            return Ok(fast);
        }
        if let HirKind::Concat(parts) = hir.kind() {
            match parts.as_slice() {
                [lead, tail] if matches!(lead.kind(), HirKind::Look(Look::Start)) => {
                    if let HirKind::Literal(lit) = unwrap_cap(tail).kind() {
                        return Ok(CompiledRegex::StartsWith(lit.0.clone()));
                    }
                }
                [lead, tail] if matches!(tail.kind(), HirKind::Look(Look::End)) => {
                    if let HirKind::Literal(lit) = unwrap_cap(lead).kind() {
                        return Ok(CompiledRegex::EndsWith(lit.0.clone()));
                    }
                }
                [lead, mid @ .., tail]
                    if !mid.is_empty()
                        && matches!(lead.kind(), HirKind::Look(Look::Start))
                        && matches!(tail.kind(), HirKind::Look(Look::End)) =>
                {
                    if let [only] = mid
                        && let ExactRegexPick::Fast(fast) = compile_exact_anchored(unwrap_cap(only))
                    {
                        return Ok(fast);
                    }
                    if let ExactRegexPick::Fast(fast) = try_prefix_ascii_class(mid) {
                        return Ok(fast);
                    }
                }
                [lead, rest @ ..]
                    if !rest.is_empty()
                        && matches!(lead.kind(), HirKind::Look(Look::Start))
                        && !matches!(
                            rest.last().map(Hir::kind),
                            Some(HirKind::Look(Look::End))
                        ) =>
                {
                    if let ExactRegexPick::Fast(fast) = try_starts_with_one_of(rest) {
                        return Ok(fast);
                    }
                }
                _ => {}
            }
        }
        let fb = anchored_first_bytes_hir(&hir);
        let has_first_byte = if fb.0 == [u64::MAX; 2] {
            Flag::Lowered
        } else {
            Flag::Raised
        };
        let regex = CompiledByteRegex::new(pat.0)
            .ok()
            .ok_or(DirectCompileError::InvalidRegex)?;
        return Ok(CompiledRegex::Full(Box::new(FullRegexData {
            regex,
            min_len,
            first_byte: fb.0,
            has_first_byte,
        })));
    }
    let regex = CompiledByteRegex::new(pat.0)
        .ok()
        .ok_or(DirectCompileError::InvalidRegex)?;
    Ok(CompiledRegex::Full(Box::new(FullRegexData {
        regex,
        min_len: 0,
        first_byte: [u64::MAX; 2],
        has_first_byte: Flag::Lowered,
    })))
}
