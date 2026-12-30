//! Anchored case-insensitive ASCII word extraction for regex fact pushdown.

use super::{classify, regex_opt};
use crate::direct_match::concepts::compiler_shape::constants::{
    MAX_CI_WORD_ALTS, RETAIN_CAP_MEDIUM,
};
use crate::direct_match::concepts::compiler_shape::schema::{
    AsciiCiLetterState, ByteScratchBuf, ByteSetChoice, CiWordState, FactConstMatch,
};
use crate::direct_match::concepts::compiler_shape::types::{
    CompilerByte, CompilerBytes, CompilerStr, WordList,
};
use crate::direct_match::concepts::program_ir::schema::ConditionRegex;
use crate::direct_match::concepts::vm_ir::schema::{CompiledFactConst, CompiledRegex};
use crate::direct_match::schema::CompiledCondition;
use regex_syntax::hir::{Class, Hir, HirKind, Look};
use ryo_language::{Count, Flag, SyntaxProperty};
use ryo_plan::pattern_plan::types::{Comparison, MatchProperty, MatchValue};
use ryo_relations::description::types::WordText;

/// Folds an inclusive ASCII byte range into `state`, returning [`Flag::Lowered`] on mismatch.
pub(super) fn fold_ci_letter_range(
    state: &mut AsciiCiLetterState,
    lo_b: CompilerByte,
    hi_b: CompilerByte,
) -> Flag {
    for byte in lo_b.0..=hi_b.0 {
        if !byte.is_ascii_alphabetic() {
            return Flag::Lowered;
        }
        let lo = byte.to_ascii_lowercase();
        if state.lower.0 == 0 {
            state.lower = CompilerByte(lo);
        } else if state.lower.0 != lo {
            return Flag::Lowered;
        } else {
            // Matches the tracked letter.
        }
        if byte.is_ascii_lowercase() {
            state.saw_lo = Flag::Raised;
        } else {
            state.saw_hi = Flag::Raised;
        }
    }
    Flag::Raised
}

/// Extracts one exact lowercase ASCII byte from a strictly-ASCII case-folded HIR atom, or `0`.
fn exact_ci_letter_byte(hir: &Hir) -> CompilerByte {
    let mut state = AsciiCiLetterState {
        lower: CompilerByte(0),
        saw_lo: Flag::Lowered,
        saw_hi: Flag::Lowered,
    };
    match hir.kind() {
        HirKind::Class(Class::Bytes(cb)) => {
            for range in cb.ranges() {
                if fold_ci_letter_range(
                    &mut state,
                    CompilerByte(range.start()),
                    CompilerByte(range.end()),
                ) == Flag::Lowered
                {
                    return CompilerByte(0);
                }
            }
        }
        HirKind::Class(Class::Unicode(cu)) => {
            for range in cu.ranges() {
                if range.end() > '\x7f' {
                    return CompilerByte(0);
                }
                let (Ok(lo_b), Ok(hi_b)) = (
                    u8::try_from(u32::from(range.start())),
                    u8::try_from(u32::from(range.end())),
                ) else {
                    return CompilerByte(0);
                };
                if fold_ci_letter_range(&mut state, CompilerByte(lo_b), CompilerByte(hi_b))
                    == Flag::Lowered
                {
                    return CompilerByte(0);
                }
            }
        }
        HirKind::Empty
        | HirKind::Literal(_)
        | HirKind::Look(_)
        | HirKind::Repetition(_)
        | HirKind::Capture(_)
        | HirKind::Concat(_)
        | HirKind::Alternation(_) => return CompilerByte(0),
    }
    if state.saw_lo == Flag::Raised && state.saw_hi == Flag::Raised {
        state.lower
    } else {
        CompilerByte(0)
    }
}

/// Returns [`Flag::Raised`] if every byte in `bytes` is non-alphabetic ASCII.
fn is_ascii_non_alpha(bytes: CompilerBytes<'_>) -> Flag {
    for &byte in bytes.0 {
        if !byte.is_ascii() || byte.is_ascii_alphabetic() {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

/// Appends one exact lowercase ASCII word matched case-insensitively by `hir` into `state.buf`.
pub(super) fn extract_ci_word<'a>(state: &mut CiWordState<'a>, hir: &'a Hir) -> Flag {
    state.stack.clear();
    if state.stack.capacity() > RETAIN_CAP_MEDIUM {
        state.stack.shrink_to(RETAIN_CAP_MEDIUM);
    }
    state.stack.push(hir);
    while let Some(node) = state.stack.pop() {
        let inner = regex_opt::unwrap_cap(node);
        match inner.kind() {
            HirKind::Literal(lit) => {
                if is_ascii_non_alpha(CompilerBytes(&lit.0)) == Flag::Raised {
                    state.buf.0.extend_from_slice(&lit.0);
                } else {
                    return Flag::Lowered;
                }
            }
            HirKind::Class(_) => {
                let byte = exact_ci_letter_byte(inner);
                if byte.0 != 0 {
                    state.buf.0.push(byte.0);
                } else {
                    return Flag::Lowered;
                }
            }
            HirKind::Concat(parts) => state.stack.extend(parts.iter().rev()),
            HirKind::Empty
            | HirKind::Look(_)
            | HirKind::Repetition(_)
            | HirKind::Capture(_)
            | HirKind::Alternation(_) => return Flag::Lowered,
        }
    }
    Flag::Raised
}

/// Extracts exact strictly-ASCII CI words from an anchored `(?i)^(?:w1|w2)$` pattern.
pub(super) fn extract_anchored_ci_words(pat: CompilerStr<'_>) -> ByteSetChoice {
    let Ok(hir) = regex_syntax::parse(pat.0) else {
        return ByteSetChoice::Absent;
    };
    let HirKind::Concat(parts) = regex_opt::unwrap_cap(&hir).kind() else {
        return ByteSetChoice::Absent;
    };
    let [first, body @ .., last] = parts.as_slice() else {
        return ByteSetChoice::Absent;
    };
    if !matches!(first.kind(), HirKind::Look(Look::Start))
        || !matches!(last.kind(), HirKind::Look(Look::End))
        || body.is_empty()
    {
        return ByteSetChoice::Absent;
    }
    let mut state = CiWordState {
        stack: Vec::new(),
        buf: ByteScratchBuf(Vec::new()),
    };
    if let [single] = body
        && let HirKind::Alternation(alts) = regex_opt::unwrap_cap(single).kind()
    {
        if alts.is_empty() || alts.len() > MAX_CI_WORD_ALTS {
            return ByteSetChoice::Absent;
        }
        let mut words = Vec::with_capacity(alts.len());
        for alt in alts {
            state.buf.0.clear();
            if state.buf.0.capacity() > RETAIN_CAP_MEDIUM {
                state.buf.0.shrink_to(RETAIN_CAP_MEDIUM);
            }
            if extract_ci_word(&mut state, alt) == Flag::Lowered || state.buf.0.is_empty() {
                return ByteSetChoice::Absent;
            }
            words.push(state.buf.0.as_slice().into());
        }
        return ByteSetChoice::Set(WordList(words.into_boxed_slice()));
    }
    for part in body {
        if extract_ci_word(&mut state, part) == Flag::Lowered {
            return ByteSetChoice::Absent;
        }
    }
    if state.buf.0.is_empty() {
        ByteSetChoice::Absent
    } else {
        ByteSetChoice::Set(WordList(Box::new([state.buf.0.into_boxed_slice()])))
    }
}

/// Returns [`Flag::Raised`] if every byte in `bytes` is lowercase or non-uppercase ASCII.
pub(super) fn is_ascii_no_upper(bytes: CompilerBytes<'_>) -> Flag {
    for &ch in bytes.0 {
        if !ch.is_ascii() || ch.is_ascii_uppercase() {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

/// Returns [`Flag::Raised`] if every word in `byte_set` is ASCII without uppercase letters.
pub(super) fn byte_set_is_ascii_no_upper(byte_set: &[WordText]) -> Flag {
    for bytes in byte_set {
        if is_ascii_no_upper(CompilerBytes(bytes.as_ref().as_bytes())) == Flag::Lowered {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

/// Extracts a case-insensitive ASCII fact test from `Lower(Read(slot, Fact(prop)))`.
pub(super) fn extract_lower_fact_const(cond: &CompiledCondition) -> FactConstMatch {
    match (
        &cond.condition.left,
        cond.condition.comparison,
        &cond.condition.right,
    ) {
        (
            MatchValue::Lower(inner),
            cmp @ (Comparison::Equal | Comparison::Unequal),
            MatchValue::Bytes(bytes),
        )
        | (
            MatchValue::Bytes(bytes),
            cmp @ (Comparison::Equal | Comparison::Unequal),
            MatchValue::Lower(inner),
        ) if let MatchValue::Read(slot, MatchProperty::Fact(prop)) = inner.as_ref()
            && (matches!(classify::is_col(*prop), Flag::Lowered)
                || matches!(prop, SyntaxProperty::BindingTarget))
            && !matches!(
                prop,
                SyntaxProperty::FlowPath | SyntaxProperty::ExpressionKey
            )
            && is_ascii_no_upper(CompilerBytes(bytes.as_ref().as_bytes())) == Flag::Raised =>
        {
            FactConstMatch::Found {
                slot: *slot,
                property: *prop,
                operator: cmp,
                expected: CompiledFactConst::BytesCi(bytes.as_ref().as_bytes().into()),
            }
        }
        (
            MatchValue::Lower(inner),
            cmp @ (Comparison::In | Comparison::NotIn),
            MatchValue::ByteSet(byte_set),
        ) if let MatchValue::Read(slot, MatchProperty::Fact(prop)) = inner.as_ref()
            && (matches!(classify::is_col(*prop), Flag::Lowered)
                || matches!(prop, SyntaxProperty::BindingTarget))
            && !matches!(
                prop,
                SyntaxProperty::FlowPath | SyntaxProperty::ExpressionKey
            )
            && byte_set_is_ascii_no_upper(byte_set.as_slice()) == Flag::Raised =>
        {
            FactConstMatch::Found {
                slot: *slot,
                property: *prop,
                operator: cmp,
                expected: CompiledFactConst::ByteSetCi(Box::from_iter(
                    byte_set
                        .iter()
                        .map(|bytes| bytes.as_ref().as_bytes().into()),
                )),
            }
        }
        _ => FactConstMatch::Absent,
    }
}

/// Extracts a regex fact comparison, simplifying exact-word regexes into `Equal`, `In`, or `BytesCi`.
pub(super) fn extract_regex_fact_const(
    slot: Count,
    prop: SyntaxProperty,
    cmp: Comparison,
    regex: &ConditionRegex,
) -> FactConstMatch {
    let ConditionRegex::Pattern(re) = regex else {
        return FactConstMatch::Absent;
    };
    if cmp == Comparison::Matches
        && let CompiledRegex::ExactOneOf(words) = re.as_ref()
    {
        if let [single] = words.as_ref() {
            return FactConstMatch::Found {
                slot,
                property: prop,
                operator: Comparison::Equal,
                expected: CompiledFactConst::Bytes(single.clone()),
            };
        }
        if !words.is_empty() {
            return FactConstMatch::Found {
                slot,
                property: prop,
                operator: Comparison::In,
                expected: CompiledFactConst::ByteSet(words.clone()),
            };
        }
    }
    if let CompiledRegex::Full(data) = re.as_ref()
        && let ByteSetChoice::Set(words) =
            extract_anchored_ci_words(CompilerStr(data.regex.0.as_str()))
    {
        if let [single] = words.0.as_ref() {
            return FactConstMatch::Found {
                slot,
                property: prop,
                operator: if cmp == Comparison::Matches {
                    Comparison::Equal
                } else {
                    Comparison::Unequal
                },
                expected: CompiledFactConst::BytesCi(single.clone()),
            };
        }
        return FactConstMatch::Found {
            slot,
            property: prop,
            operator: if cmp == Comparison::Matches {
                Comparison::In
            } else {
                Comparison::NotIn
            },
            expected: CompiledFactConst::ByteSetCi(words.0),
        };
    }
    FactConstMatch::Found {
        slot,
        property: prop,
        operator: cmp,
        expected: CompiledFactConst::Regex(re.clone()),
    }
}
