//! HIR-based regex lowering into fast prefix/suffix/class matchers and screen entries.

use super::super::types::{PackRegexCache, RegexScreenCompileBuf};
use super::{regex_opt_ci_words, regex_opt_first_bytes, regex_opt_screen};
use crate::direct_match::concepts::compiler_screening::types::{
    AsciiClassMask, CiAsciiWords, ExactRegexPick, LitAltSlices, RegexScreenSpec,
    WholeFileRegexScreen,
};
use crate::direct_match::concepts::compiler_shape::constants::{
    ASCII_LIMIT, WORD_MASK, WORD_SHIFT,
};
use crate::direct_match::concepts::compiler_shape::types::{
    CompilerByte, CompilerBytes, CompilerStr, FirstByteMask,
};
use crate::direct_match::concepts::program_ir::schema::RegexPatternKey;
use crate::direct_match::concepts::screen_ir::schema::RegexScreenEntry;
use crate::direct_match::concepts::vm_ir::schema::{
    AnyAsciiOrWordsData, CompiledRegex, FullRegexData, PrefixAsciiClassData, RequiredNeedle,
    StartsWithOneOfData,
};
use crate::direct_match::concepts::vm_search::schema::CompiledByteRegex;
use crate::direct_match::errors::DirectCompileError;
use regex_syntax::hir::{Class, Hir, HirKind, Look};
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::{Count, Flag};

/// Creates an empty pack-local regex deduplication cache.
pub(super) fn empty_regex_cache() -> PackRegexCache {
    PackRegexCache {
        compiled: FxHashMap::with_capacity_and_hasher(0_usize, FxBuildHasher),
        raw: FxHashMap::with_capacity_and_hasher(0_usize, FxBuildHasher),
    }
}

/// Returns a cached raw `CompiledByteRegex`, compiling once per unique pattern in the pack.
pub(super) fn compile_raw_regex_cached(
    pat: CompilerStr<'_>,
    cache: &mut PackRegexCache,
) -> Result<CompiledByteRegex, DirectCompileError> {
    cache.compile_raw(pat)
}

/// Strips outer capturing-group wrappers from `hir`.
#[inline]
pub(super) fn unwrap_cap(hir: &Hir) -> &Hir {
    regex_opt_ci_words::unwrap_cap(hir)
}

/// Extracts required literal needles from `hir` and appends them into `out`.
#[inline]
pub(super) fn extract_hir_needles(hir: &Hir, out: &mut Vec<RequiredNeedle>) {
    regex_opt_screen::extract_hir_needles(hir, out);
}

/// Extracts required case-insensitive ASCII words from `hir` for whole-file screening.
#[inline]
pub(super) fn extract_ci_ascii_words(hir: &Hir) -> CiAsciiWords {
    regex_opt_ci_words::extract_ci_ascii_words(hir)
}

/// Classifies an unanchored HIR for whole-file pre-parse `RegexScreen` eligibility and literal hoisting.
#[inline]
pub(super) fn classify_whole_file_screen(hir: &Hir) -> WholeFileRegexScreen {
    regex_opt_screen::classify_whole_file_screen(hir)
}

/// Compiles a `RegexScreenSpec` into a specialized whole-file `RegexScreenEntry`.
#[inline]
pub(super) fn compile_regex_screen_entry(
    spec: &RegexScreenSpec,
    buf: &mut RegexScreenCompileBuf<'_>,
) -> Result<RegexScreenEntry, DirectCompileError> {
    regex_opt_screen::compile_regex_screen_entry(spec, buf)
}

/// Returns `mask` with the bit corresponding to an ASCII byte set.
fn with_ascii_bit(mut mask: FirstByteMask, byte: CompilerByte) -> FirstByteMask {
    let idx = usize::from(byte.0 >> WORD_SHIFT);
    if let Some(slot) = mask.0.get_mut(idx) {
        *slot |= 1_u64 << (byte.0 & WORD_MASK);
    }
    mask
}

/// Extracts up to `max_alts` borrowed literal alternatives from `hir`.
fn extract_lit_alts_capped(hir: &Hir, max_alts: Count) -> LitAltSlices<'_> {
    let inner = regex_opt_ci_words::unwrap_cap(hir);
    match inner.kind() {
        HirKind::Literal(lit) => LitAltSlices::Alts(vec![CompilerBytes(lit.0.as_ref())]),
        HirKind::Alternation(alts) if !alts.is_empty() && alts.len() <= max_alts.0 => {
            let mut out = Vec::with_capacity(alts.len());
            for alt in alts {
                if let HirKind::Literal(lit) = regex_opt_ci_words::unwrap_cap(alt).kind() {
                    out.push(CompilerBytes(lit.0.as_ref()));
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

/// Extracts a 128-bit ASCII character class mask in a single pass if `hir` is a pure-ASCII class.
fn ascii_class_mask(hir: &Hir) -> AsciiClassMask {
    match regex_opt_ci_words::unwrap_cap(hir).kind() {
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
            AsciiClassMask::Mask(FirstByteMask(mask))
        }
        HirKind::Class(Class::Unicode(cu)) => {
            let mut mask = [0_u64; 2];
            for range in cu.ranges() {
                if range.end() > '\x7f' {
                    return AsciiClassMask::Absent;
                }
                let (Ok(lo), Ok(hi)) = (
                    u8::try_from(u32::from(range.start())),
                    u8::try_from(u32::from(range.end())),
                ) else {
                    return AsciiClassMask::Absent;
                };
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
            AsciiClassMask::Mask(FirstByteMask(mask))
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
    let alts;
    let suffix: CompilerBytes<'_>;
    match rest {
        [only] => {
            let LitAltSlices::Alts(found) = extract_lit_alts_capped(only, Count(32)) else {
                return ExactRegexPick::Absent;
            };
            alts = found;
            suffix = CompilerBytes(&[]);
        }
        [alt, suf] => {
            let LitAltSlices::Alts(found) = extract_lit_alts_capped(alt, Count(32)) else {
                return ExactRegexPick::Absent;
            };
            let HirKind::Literal(lit) = regex_opt_ci_words::unwrap_cap(suf).kind() else {
                return ExactRegexPick::Absent;
            };
            alts = found;
            suffix = CompilerBytes(lit.0.as_ref());
        }
        _ => return ExactRegexPick::Absent,
    }
    if alts.len() < 2 {
        return ExactRegexPick::Absent;
    }
    let mut prefixes = Vec::with_capacity(alts.len());
    let mut combined = Vec::with_capacity(32);
    let mut first_byte = FirstByteMask([0_u64; 2]);
    let mut all_ascii = Flag::Raised;
    let mut min_len = usize::MAX;
    for alt in alts {
        combined.clear();
        combined.extend_from_slice(alt.0);
        combined.extend_from_slice(suffix.0);
        min_len = min_len.min(combined.len());
        match combined.first().copied() {
            Some(byte) if byte < ASCII_LIMIT => {
                first_byte = with_ascii_bit(first_byte, CompilerByte(byte));
            }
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
    if let LitAltSlices::Alts(alts) = extract_lit_alts_capped(inner, Count(16)) {
        let raw: Box<[Box<[u8]>]> = alts
            .into_iter()
            .map(|slice| Box::<[u8]>::from(slice.0))
            .collect();
        return ExactRegexPick::Fast(CompiledRegex::ExactOneOf(raw));
    }
    if let AsciiClassMask::Mask(mask) = ascii_class_mask(inner) {
        return ExactRegexPick::Fast(CompiledRegex::SingleByteClass(mask.0));
    }
    ExactRegexPick::Absent
}

/// Attempts to lower `^prefix[class]{min,}$` into `CompiledRegex::PrefixAsciiClass`.
fn try_prefix_ascii_class(parts: &[Hir]) -> ExactRegexPick {
    let prefix: Box<[u8]>;
    let rep_hir: &Hir;
    match parts {
        [rep] => {
            prefix = Box::from([]);
            rep_hir = rep;
        }
        [lit, rep] => {
            let HirKind::Literal(lit_bytes) = regex_opt_ci_words::unwrap_cap(lit).kind() else {
                return ExactRegexPick::Absent;
            };
            prefix = lit_bytes.0.clone();
            rep_hir = rep;
        }
        _ => return ExactRegexPick::Absent,
    }
    let HirKind::Repetition(rep) = regex_opt_ci_words::unwrap_cap(rep_hir).kind() else {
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
            class: class.0,
            min_rep,
        },
    )))
}

/// Attempts to lower an unanchored ASCII class or small literal alternation into `AnyAsciiOrWords`.
fn try_any_ascii_or_words(hir: &Hir) -> ExactRegexPick {
    let inner = regex_opt_ci_words::unwrap_cap(hir);
    if let AsciiClassMask::Mask(mask) = ascii_class_mask(inner) {
        return ExactRegexPick::Fast(CompiledRegex::AnyAsciiOrWords(Box::new(
            AnyAsciiOrWordsData {
                mask: mask.0,
                words: Box::from([]),
            },
        )));
    }
    let HirKind::Alternation(alts) = inner.kind() else {
        return ExactRegexPick::Absent;
    };
    if alts.is_empty() || alts.len() > 16 {
        return ExactRegexPick::Absent;
    }
    let mut mask = FirstByteMask([0_u64; 2]);
    let mut words: Vec<CompilerBytes<'_>> = Vec::with_capacity(alts.len());
    for alt in alts {
        let sub = regex_opt_ci_words::unwrap_cap(alt);
        if let AsciiClassMask::Mask(sub_mask) = ascii_class_mask(sub) {
            mask.0[0] |= sub_mask.0[0];
            mask.0[1] |= sub_mask.0[1];
        } else if let HirKind::Literal(lit) = sub.kind() {
            if lit.0.is_empty() {
                return ExactRegexPick::Absent;
            }
            if let [byte] = lit.0.as_ref()
                && *byte < ASCII_LIMIT
            {
                mask = with_ascii_bit(mask, CompilerByte(*byte));
            } else {
                words.push(CompilerBytes(lit.0.as_ref()));
            }
        } else {
            return ExactRegexPick::Absent;
        }
    }
    if mask.0 == [0, 0] && words.is_empty() {
        return ExactRegexPick::Absent;
    }
    let boxed_words: Box<[Box<[u8]>]> = words
        .into_iter()
        .map(|slice| Box::<[u8]>::from(slice.0))
        .collect();
    ExactRegexPick::Fast(CompiledRegex::AnyAsciiOrWords(Box::new(
        AnyAsciiOrWordsData {
            mask: mask.0,
            words: boxed_words,
        },
    )))
}

/// Compiles a regex pattern string into the fastest specialized `CompiledRegex`, cached per pack.
pub(super) fn compile_compiled_regex(
    pat: CompilerStr<'_>,
    cache: &mut PackRegexCache,
) -> Result<CompiledRegex, DirectCompileError> {
    if let Some(existing) = cache.compiled.get(pat.0) {
        return Ok(existing.clone());
    }
    let compiled = if let Ok(hir) = regex_syntax::parse(pat.0) {
        let min_len = hir.properties().minimum_len().unwrap_or(0);
        let fast_opt = if let ExactRegexPick::Fast(fast) = try_any_ascii_or_words(&hir) {
            ExactRegexPick::Fast(fast)
        } else if let HirKind::Concat(parts) = hir.kind() {
            match parts.as_slice() {
                [lead, tail] if matches!(lead.kind(), HirKind::Look(Look::Start)) => {
                    if let HirKind::Literal(lit) = regex_opt_ci_words::unwrap_cap(tail).kind() {
                        ExactRegexPick::Fast(CompiledRegex::StartsWith(lit.0.clone()))
                    } else {
                        ExactRegexPick::Absent
                    }
                }
                [lead, tail] if matches!(tail.kind(), HirKind::Look(Look::End)) => {
                    if let HirKind::Literal(lit) = regex_opt_ci_words::unwrap_cap(lead).kind() {
                        ExactRegexPick::Fast(CompiledRegex::EndsWith(lit.0.clone()))
                    } else {
                        ExactRegexPick::Absent
                    }
                }
                [lead, mid @ .., tail]
                    if !mid.is_empty()
                        && matches!(lead.kind(), HirKind::Look(Look::Start))
                        && matches!(tail.kind(), HirKind::Look(Look::End)) =>
                {
                    if let [only] = mid
                        && let ExactRegexPick::Fast(fast) =
                            compile_exact_anchored(regex_opt_ci_words::unwrap_cap(only))
                    {
                        ExactRegexPick::Fast(fast)
                    } else {
                        try_prefix_ascii_class(mid)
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
                    try_starts_with_one_of(rest)
                }
                _ => ExactRegexPick::Absent,
            }
        } else {
            ExactRegexPick::Absent
        };
        match fast_opt {
            ExactRegexPick::Fast(fast) => fast,
            ExactRegexPick::Absent => {
                let fb = regex_opt_first_bytes::anchored_first_bytes_hir(&hir);
                let has_first_byte = if fb.0 == [u64::MAX; 2] {
                    Flag::Lowered
                } else {
                    Flag::Raised
                };
                let regex = cache.compile_raw(pat)?;
                CompiledRegex::Full(Box::new(FullRegexData {
                    regex,
                    min_len,
                    first_byte: fb.0,
                    has_first_byte,
                }))
            }
        }
    } else {
        let regex = cache.compile_raw(pat)?;
        CompiledRegex::Full(Box::new(FullRegexData {
            regex,
            min_len: 0,
            first_byte: [u64::MAX; 2],
            has_first_byte: Flag::Lowered,
        }))
    };
    cache
        .compiled
        .extend([(RegexPatternKey(Box::from(pat.0)), compiled.clone())]);
    Ok(compiled)
}
