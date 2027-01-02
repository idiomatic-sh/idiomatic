//! HIR-based regex lowering into fast prefix/suffix/class matchers and required-needle extraction.

use super::super::types::{ActiveHirSeq, PackRegexCache};
use super::{classify, regex_opt_first_bytes, search_build};
use crate::direct_match::concepts::compiler_screening::types::{
    AsciiClassMask, ExactRegexPick, LitAltSlices,
};
use crate::direct_match::concepts::compiler_shape::constants::{
    ASCII_LIMIT, WORD_MASK, WORD_SHIFT,
};
use crate::direct_match::concepts::compiler_shape::types::{
    CompilerByte, CompilerBytes, CompilerStr, FirstByteMask,
};
use crate::direct_match::concepts::program_ir::schema::RegexPatternKey;
use crate::direct_match::concepts::vm_ir::schema::{
    AnyAsciiOrWordsData, CompiledNeedle, CompiledRegex, FullRegexData, PrefixAsciiClassData,
    RequiredNeedle, StartsWithOneOfData,
};
use crate::direct_match::concepts::vm_search::schema::{CompiledByteRegex, SingleNeedleBytes};
use crate::direct_match::errors::DirectCompileError;
use regex_syntax::hir::literal::Extractor;
use regex_syntax::hir::{Class, Hir, HirKind, Look};
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::{Count, Flag};
use std::slice;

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

/// Returns the exact ASCII byte length of one case-insensitive literal/letter-pair HIR atom, or `Count(0)` if ineligible.
fn ci_ascii_atom_len(hir: &Hir) -> Count {
    let len = match unwrap_cap(hir).kind() {
        HirKind::Literal(lit) if lit.0.is_ascii() => lit.0.len(),
        HirKind::Class(Class::Bytes(cb)) => match cb.ranges() {
            [lo, hi]
                if lo.start() == lo.end()
                    && hi.start() == hi.end()
                    && lo.start().is_ascii_uppercase()
                    && hi.start() == (lo.start() | 0x20_u8) =>
            {
                1
            }
            _ => 0,
        },
        HirKind::Class(Class::Unicode(cu)) => match cu.ranges() {
            [lo, hi]
                if lo.start() == lo.end()
                    && hi.start() == hi.end()
                    && lo.start().is_ascii_uppercase()
                    && hi.start().eq_ignore_ascii_case(&lo.start()) =>
            {
                1
            }
            _ => 0,
        },
        _ => 0,
    };
    Count(len)
}

/// Returns whether a single HIR branch is a pure ASCII literal/case-fold sequence of length `>= 4`.
fn is_ci_ascii_word_branch(hir: &Hir) -> Flag {
    let inner = unwrap_cap(hir);
    let total = match inner.kind() {
        HirKind::Concat(parts) => {
            let mut sum = 0_usize;
            for part in parts {
                let len = ci_ascii_atom_len(part).0;
                if len == 0 {
                    return Flag::Lowered;
                }
                sum += len;
            }
            sum
        }
        _ => ci_ascii_atom_len(inner).0,
    };
    if total >= 4 {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Returns whether `root` is a single word or small (`<= 16`) alternation of `>= 4`-byte case-folded ASCII words.
pub(super) fn is_ci_ascii_word_hir(root: &Hir) -> Flag {
    let inner = unwrap_cap(root);
    match inner.kind() {
        HirKind::Alternation(alts) if !alts.is_empty() && alts.len() <= 16 => {
            for alt in alts {
                if is_ci_ascii_word_branch(alt) == Flag::Lowered {
                    return Flag::Lowered;
                }
            }
            Flag::Raised
        }
        _ => is_ci_ascii_word_branch(inner),
    }
}

/// Strips outer capturing-group wrappers from `hir`.
#[inline]
pub(super) fn unwrap_cap(mut hir: &Hir) -> &Hir {
    while let HirKind::Capture(cap) = hir.kind() {
        hir = &cap.sub;
    }
    hir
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
    let mut scratch: Vec<CompiledNeedle> = Vec::with_capacity(6);
    let mut part_idx = 0_usize;
    let mut active_seq = ActiveHirSeq::Idle;
    let mut lit_idx = 0_usize;
    loop {
        if let ActiveHirSeq::Active(seq) = &active_seq {
            let Some(lits) = seq.literals() else {
                active_seq = ActiveHirSeq::Idle;
                continue;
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
    let inner = unwrap_cap(hir);
    match inner.kind() {
        HirKind::Literal(lit) => LitAltSlices::Alts(vec![CompilerBytes(lit.0.as_ref())]),
        HirKind::Alternation(alts) if !alts.is_empty() && alts.len() <= max_alts.0 => {
            let mut out = Vec::with_capacity(alts.len());
            for alt in alts {
                if let HirKind::Literal(lit) = unwrap_cap(alt).kind() {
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
            let HirKind::Literal(lit) = unwrap_cap(suf).kind() else {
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
            let HirKind::Literal(lit_bytes) = unwrap_cap(lit).kind() else {
                return ExactRegexPick::Absent;
            };
            prefix = lit_bytes.0.clone();
            rep_hir = rep;
        }
        _ => return ExactRegexPick::Absent,
    }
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
            class: class.0,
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
        let sub = unwrap_cap(alt);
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
                    if let HirKind::Literal(lit) = unwrap_cap(tail).kind() {
                        ExactRegexPick::Fast(CompiledRegex::StartsWith(lit.0.clone()))
                    } else {
                        ExactRegexPick::Absent
                    }
                }
                [lead, tail] if matches!(tail.kind(), HirKind::Look(Look::End)) => {
                    if let HirKind::Literal(lit) = unwrap_cap(lead).kind() {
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
                        && let ExactRegexPick::Fast(fast) = compile_exact_anchored(unwrap_cap(only))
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
