//! HIR-based regex lowering into fast prefix/suffix/class matchers and screen entries.

mod screen;

use super::super::constants::{ASCII_LIMIT, WORD_MASK, WORD_SHIFT};
use super::super::types::{
    ByteBox, CiAsciiWords, CompilerStr, ExactRegexPick, FirstByteMask, FirstByteStep,
    RegexScreenSpec,
};
use crate::direct_match::concepts::vm_ir::schema::{
    AnyAsciiOrWordsData, CompiledRegex, FullRegexData, PrefixAsciiClassData, RequiredNeedle,
    StartsWithOneOfData,
};
use crate::direct_match::concepts::vm_ir::search::CompiledByteRegex;
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::internal::RegexScreenEntry;
use regex_syntax::hir::{Class, ClassBytes, ClassUnicode, Hir, HirKind, Look};
use ryo_language::Flag;

/// Extracts required literal needles from `hir` and appends them into `out`.
#[inline]
pub(super) fn extract_hir_needles(hir: &Hir, out: &mut Vec<RequiredNeedle>) {
    screen::extract_hir_needles(hir, out);
}

/// Extracts required case-insensitive ASCII words from `hir` for whole-file screening.
#[inline]
pub(super) fn extract_ci_ascii_words(hir: &Hir) -> CiAsciiWords {
    screen::extract_ci_ascii_words(hir)
}

/// Compiles a `RegexScreenSpec` into a specialized whole-file `RegexScreenEntry`.
#[inline]
pub(super) fn compile_regex_screen_entry(
    spec: &RegexScreenSpec,
    ci_words: &mut Vec<ByteBox>,
) -> Result<RegexScreenEntry, DirectCompileError> {
    screen::compile_regex_screen_entry(spec, ci_words)
}

/// Sets the bit corresponding to an ASCII byte in a 128-bit two-word mask.
fn set_ascii_bit(mask: &mut [u64; 2], byte: u8) {
    if let Some(word) = mask.get_mut(usize::from(byte >> WORD_SHIFT)) {
        *word |= 1_u64 << (byte & WORD_MASK);
    }
}

/// Sets all ASCII bits in `lo..=hi` (where `lo <= hi < ASCII_LIMIT`) in a 128-bit two-word mask.
fn set_ascii_range_bits(mask: &mut [u64; 2], lo: u8, hi: u8) {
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

/// Extracts up to 16 borrowed literal alternatives from `hir`.
fn extract_lit_alts(hir: &Hir) -> LitAltSlices<'_> {
    extract_lit_alts_capped(hir, 16)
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
    let mut first_byte = [0_u64; 2];
    let mut all_ascii = Flag::Raised;
    let mut min_len = usize::MAX;
    for alt in alts {
        combined.clear();
        combined.extend_from_slice(alt);
        combined.extend_from_slice(suffix);
        min_len = min_len.min(combined.len());
        match combined.first().copied() {
            Some(byte) if byte < ASCII_LIMIT => set_ascii_bit(&mut first_byte, byte),
            _ => all_ascii = Flag::Lowered,
        }
        prefixes.push(Box::<[u8]>::from(combined.as_slice()));
    }
    ExactRegexPick::Fast(CompiledRegex::StartsWithOneOf(Box::new(
        StartsWithOneOfData {
            prefixes: prefixes.into_boxed_slice(),
            first_byte: if all_ascii == Flag::Raised {
                first_byte
            } else {
                [u64::MAX; 2]
            },
            has_first_byte: all_ascii,
            min_len: if min_len == usize::MAX { 0 } else { min_len },
        },
    )))
}

/// Builds a 128-bit ASCII bitmask from a byte class whose ranges are strictly ASCII.
fn byte_class_mask(cb: &ClassBytes) -> FirstByteMask {
    let mut mask = [0_u64; 2];
    for range in cb.ranges() {
        set_ascii_range_bits(&mut mask, range.start(), range.end());
    }
    FirstByteMask(mask)
}

/// Builds a 128-bit ASCII bitmask from a Unicode class whose ranges are strictly ASCII.
fn unicode_ascii_mask(cu: &ClassUnicode) -> FirstByteMask {
    let mut mask = [0_u64; 2];
    for range in cu.ranges() {
        let lo = u8::try_from(u32::from(range.start())).unwrap_or(0);
        let hi = u8::try_from(u32::from(range.end())).unwrap_or(127);
        set_ascii_range_bits(&mut mask, lo, hi);
    }
    FirstByteMask(mask)
}

/// Attempts to lower a `^...$` anchored expression into `ExactOneOf` or `SingleByteClass`.
fn compile_exact_anchored(inner: &Hir) -> ExactRegexPick {
    if let LitAltSlices::Alts(alts) = extract_lit_alts(inner) {
        let raw: Box<[Box<[u8]>]> = alts.into_iter().map(Box::<[u8]>::from).collect();
        return ExactRegexPick::Fast(CompiledRegex::ExactOneOf(raw));
    }
    match inner.kind() {
        HirKind::Class(Class::Bytes(cb))
            if cb.ranges().iter().all(|range| range.end() < ASCII_LIMIT) =>
        {
            ExactRegexPick::Fast(CompiledRegex::SingleByteClass(byte_class_mask(cb).0))
        }
        HirKind::Class(Class::Unicode(cu))
            if cu.ranges().iter().all(|range| range.end() <= '\x7f') =>
        {
            ExactRegexPick::Fast(CompiledRegex::SingleByteClass(unicode_ascii_mask(cu).0))
        }
        HirKind::Empty
        | HirKind::Literal(_)
        | HirKind::Class(_)
        | HirKind::Look(_)
        | HirKind::Repetition(_)
        | HirKind::Capture(_)
        | HirKind::Concat(_)
        | HirKind::Alternation(_) => ExactRegexPick::Absent,
    }
}

/// Result of extracting a pure-ASCII character class bitmask from an HIR node.
enum AsciiClassMask {
    /// Node is not a pure-ASCII character class.
    Absent,
    /// Extracted 128-bit ASCII membership bitmask.
    Mask([u64; 2]),
}

/// Extracts a 128-bit ASCII character class mask if `hir` is a pure-ASCII class.
fn ascii_class_mask(hir: &Hir) -> AsciiClassMask {
    match unwrap_cap(hir).kind() {
        HirKind::Class(Class::Bytes(cb))
            if cb.ranges().iter().all(|range| range.end() < ASCII_LIMIT) =>
        {
            AsciiClassMask::Mask(byte_class_mask(cb).0)
        }
        HirKind::Class(Class::Unicode(cu))
            if cu.ranges().iter().all(|range| range.end() <= '\x7f') =>
        {
            AsciiClassMask::Mask(unicode_ascii_mask(cu).0)
        }
        HirKind::Empty
        | HirKind::Literal(_)
        | HirKind::Class(_)
        | HirKind::Look(_)
        | HirKind::Repetition(_)
        | HirKind::Capture(_)
        | HirKind::Concat(_)
        | HirKind::Alternation(_) => AsciiClassMask::Absent,
    }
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
    let mut mask = [0_u64; 2];
    let mut words: Vec<&[u8]> = Vec::new();
    for alt in alts {
        let sub = unwrap_cap(alt);
        if let AsciiClassMask::Mask(sub_mask) = ascii_class_mask(sub) {
            mask[0] |= sub_mask[0];
            mask[1] |= sub_mask[1];
        } else if let HirKind::Literal(lit) = sub.kind() {
            if lit.0.is_empty() {
                return ExactRegexPick::Absent;
            }
            if let [byte] = lit.0.as_ref()
                && *byte < ASCII_LIMIT
            {
                set_ascii_bit(&mut mask, *byte);
            } else {
                words.push(lit.0.as_ref());
            }
        } else {
            return ExactRegexPick::Absent;
        }
    }
    if mask == [0, 0] && words.is_empty() {
        return ExactRegexPick::Absent;
    }
    let boxed_words: Box<[Box<[u8]>]> = words.into_iter().map(Box::<[u8]>::from).collect();
    ExactRegexPick::Fast(CompiledRegex::AnyAsciiOrWords(Box::new(
        AnyAsciiOrWordsData {
            mask,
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

/// Continuation frame for iterative first-byte HIR evaluation.
#[derive(Clone, Copy)]
enum FirstByteCont<'a> {
    /// Forces the returned sub-expression result to be nullable (`rep.min == 0`).
    ForceNullable,
    /// Pending concatenation tail with accumulated first-byte mask so far.
    Concat {
        /// Remaining concatenation siblings to inspect if the current child is nullable.
        rest: &'a [Hir],
        /// Union of first-byte masks from earlier nullable siblings.
        mask: [u64; 2],
    },
    /// Pending alternation tail with accumulated first-byte mask and nullability.
    Alt {
        /// Remaining alternation branches to evaluate.
        rest: &'a [Hir],
        /// Union of first-byte masks from completed branches.
        mask: [u64; 2],
        /// Raised if any completed branch was nullable.
        nullable: Flag,
    },
}

/// Current state machine transition for iterative `walk_first_bytes`.
enum FirstByteWork<'a> {
    /// Evaluate the HIR node `hir`.
    Eval(&'a Hir),
    /// Return an exact ASCII first-byte mask and nullability to the top continuation.
    Return {
        /// Exact ASCII first-byte mask.
        mask: [u64; 2],
        /// Whether the sub-expression can match empty.
        nullable: Flag,
    },
}

/// Result of stepping the iterative first-byte walker one transition.
enum FirstByteTransition<'a> {
    /// Continue with the next work item.
    Next(FirstByteWork<'a>),
    /// Bail out immediately because arbitrary bytes may start the expression.
    Unbounded,
}

/// Evaluates one `Hir` node for `walk_first_bytes`, pushing any continuations onto `stack`.
fn eval_first_bytes_node<'a>(
    hir: &'a Hir,
    stack: &mut Vec<FirstByteCont<'a>>,
) -> FirstByteTransition<'a> {
    match hir.kind() {
        HirKind::Empty => FirstByteTransition::Next(FirstByteWork::Return {
            mask: [0, 0],
            nullable: Flag::Raised,
        }),
        HirKind::Look(look) => {
            if matches!(
                look,
                Look::Start
                    | Look::StartLF
                    | Look::StartCRLF
                    | Look::WordAscii
                    | Look::WordAsciiNegate
                    | Look::WordUnicode
                    | Look::WordUnicodeNegate
                    | Look::WordStartAscii
                    | Look::WordStartUnicode
                    | Look::WordStartHalfAscii
                    | Look::WordStartHalfUnicode
            ) {
                FirstByteTransition::Next(FirstByteWork::Return {
                    mask: [0, 0],
                    nullable: Flag::Raised,
                })
            } else {
                FirstByteTransition::Unbounded
            }
        }
        HirKind::Literal(lit) => match lit.0.first().copied() {
            Some(byte) if byte < ASCII_LIMIT => {
                let mut mask = [0_u64; 2];
                set_ascii_bit(&mut mask, byte);
                FirstByteTransition::Next(FirstByteWork::Return {
                    mask,
                    nullable: Flag::Lowered,
                })
            }
            _ => FirstByteTransition::Unbounded,
        },
        HirKind::Class(Class::Bytes(_) | Class::Unicode(_)) => {
            let AsciiClassMask::Mask(mask) = ascii_class_mask(hir) else {
                return FirstByteTransition::Unbounded;
            };
            FirstByteTransition::Next(FirstByteWork::Return {
                mask,
                nullable: Flag::Lowered,
            })
        }
        HirKind::Capture(cap) => FirstByteTransition::Next(FirstByteWork::Eval(&cap.sub)),
        HirKind::Repetition(rep) => {
            if rep.min == 0 {
                stack.push(FirstByteCont::ForceNullable);
            }
            FirstByteTransition::Next(FirstByteWork::Eval(&rep.sub))
        }
        HirKind::Concat(parts) => {
            if let Some((first, rest)) = parts.split_first() {
                if !rest.is_empty() {
                    stack.push(FirstByteCont::Concat { rest, mask: [0, 0] });
                }
                FirstByteTransition::Next(FirstByteWork::Eval(first))
            } else {
                FirstByteTransition::Next(FirstByteWork::Return {
                    mask: [0, 0],
                    nullable: Flag::Raised,
                })
            }
        }
        HirKind::Alternation(alts) => {
            if let Some((first, rest)) = alts.split_first() {
                if !rest.is_empty() {
                    stack.push(FirstByteCont::Alt {
                        rest,
                        mask: [0, 0],
                        nullable: Flag::Lowered,
                    });
                }
                FirstByteTransition::Next(FirstByteWork::Eval(first))
            } else {
                FirstByteTransition::Unbounded
            }
        }
    }
}

/// Returned ASCII first-byte mask and nullability pair passed into a continuation frame.
#[derive(Clone, Copy)]
struct FirstByteReturn {
    /// Allowed ASCII starting bytes.
    mask: [u64; 2],
    /// Whether the evaluated subexpression can match the empty string.
    nullable: Flag,
}

/// Applies one continuation frame to a returned `(mask, nullable)` pair.
fn apply_first_bytes_cont<'a>(
    cont: FirstByteCont<'a>,
    ret: FirstByteReturn,
    stack: &mut Vec<FirstByteCont<'a>>,
) -> FirstByteWork<'a> {
    match cont {
        FirstByteCont::ForceNullable => FirstByteWork::Return {
            mask: ret.mask,
            nullable: Flag::Raised,
        },
        FirstByteCont::Concat {
            rest,
            mask: mut acc,
        } => {
            acc[0] |= ret.mask[0];
            acc[1] |= ret.mask[1];
            if ret.nullable == Flag::Lowered {
                FirstByteWork::Return {
                    mask: acc,
                    nullable: Flag::Lowered,
                }
            } else if let Some((next, tail)) = rest.split_first() {
                stack.push(FirstByteCont::Concat {
                    rest: tail,
                    mask: acc,
                });
                FirstByteWork::Eval(next)
            } else {
                FirstByteWork::Return {
                    mask: acc,
                    nullable: Flag::Raised,
                }
            }
        }
        FirstByteCont::Alt {
            rest,
            mask: mut acc,
            nullable: mut acc_null,
        } => {
            acc[0] |= ret.mask[0];
            acc[1] |= ret.mask[1];
            if ret.nullable == Flag::Raised {
                acc_null = Flag::Raised;
            }
            if let Some((next, tail)) = rest.split_first() {
                stack.push(FirstByteCont::Alt {
                    rest: tail,
                    mask: acc,
                    nullable: acc_null,
                });
                FirstByteWork::Eval(next)
            } else {
                FirstByteWork::Return {
                    mask: acc,
                    nullable: acc_null,
                }
            }
        }
    }
}

/// Iteratively computes the exact ASCII first-byte set and nullability of `root`.
fn walk_first_bytes(root: &Hir) -> FirstByteStep {
    let mut stack: Vec<FirstByteCont<'_>> = Vec::new();
    let mut current = FirstByteWork::Eval(root);
    loop {
        match current {
            FirstByteWork::Eval(hir) => match eval_first_bytes_node(hir, &mut stack) {
                FirstByteTransition::Next(next) => current = next,
                FirstByteTransition::Unbounded => return FirstByteStep::Unbounded,
            },
            FirstByteWork::Return { mask, nullable } => {
                let Some(cont) = stack.pop() else {
                    return FirstByteStep::Exact {
                        mask: FirstByteMask(mask),
                        nullable,
                    };
                };
                current =
                    apply_first_bytes_cont(cont, FirstByteReturn { mask, nullable }, &mut stack);
            }
        }
    }
}

/// Computes the allowed ASCII first-byte mask for a `^`-anchored HIR expression.
fn anchored_first_bytes_hir(hir: &Hir) -> FirstByteMask {
    let HirKind::Concat(parts) = hir.kind() else {
        return FirstByteMask([u64::MAX; 2]);
    };
    let Some(first) = parts.first() else {
        return FirstByteMask([u64::MAX; 2]);
    };
    if !matches!(first.kind(), HirKind::Look(Look::Start)) {
        return FirstByteMask([u64::MAX; 2]);
    }
    let mut mask = [0_u64; 2];
    for part in parts.iter().skip(1) {
        match walk_first_bytes(part) {
            FirstByteStep::Unbounded => return FirstByteMask([u64::MAX; 2]),
            FirstByteStep::Exact {
                mask: sub,
                nullable,
            } => {
                mask[0] |= sub.0[0];
                mask[1] |= sub.0[1];
                if nullable == Flag::Lowered {
                    return FirstByteMask(mask);
                }
            }
        }
    }
    FirstByteMask([u64::MAX; 2])
}
