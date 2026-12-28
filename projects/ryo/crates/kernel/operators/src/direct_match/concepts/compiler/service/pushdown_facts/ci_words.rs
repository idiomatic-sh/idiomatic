//! Anchored case-insensitive ASCII word extraction for regex fact pushdown.

use super::super::super::types::local::FactConstMatch;
use super::super::super::types::local::WordList;
use super::super::{classify, regex_opt};
use crate::direct_match::concepts::vm_ir::schema::{CompiledFactConst, CompiledRegex};
use crate::direct_match::schema::CompiledCondition;
use crate::direct_match::schema::internal::ConditionRegex;
use regex_syntax::hir::{Class, Hir, HirKind, Look};
use ryo_language::{Flag, SyntaxProperty};
use ryo_plan::pattern_plan::types::{Comparison, MatchProperty, MatchValue};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;

/// Accumulator verifying that an ASCII character class matches both cases of one letter.
struct AsciiCiLetterState {
    /// Tracked lowercase ASCII letter byte, or `0` before the first letter is seen.
    lower: u8,
    /// Whether the lowercase variant has been observed.
    saw_lo: Flag,
    /// Whether the uppercase variant has been observed.
    saw_hi: Flag,
}

impl AsciiCiLetterState {
    /// Folds an inclusive ASCII byte range into `self`, returning [`Flag::Lowered`] on mismatch.
    fn fold_range(&mut self, lo_b: u8, hi_b: u8) -> Flag {
        for byte in lo_b..=hi_b {
            if !byte.is_ascii_alphabetic() {
                return Flag::Lowered;
            }
            let lo = byte.to_ascii_lowercase();
            if self.lower == 0 {
                self.lower = lo;
            } else if self.lower != lo {
                return Flag::Lowered;
            } else {
                // Matches the tracked letter.
            }
            if byte.is_ascii_lowercase() {
                self.saw_lo = Flag::Raised;
            } else {
                self.saw_hi = Flag::Raised;
            }
        }
        Flag::Raised
    }

    /// Extracts one exact lowercase ASCII byte from a strictly-ASCII case-folded HIR atom, or `0`.
    fn exact_byte(hir: &Hir) -> u8 {
        let mut state = Self {
            lower: 0,
            saw_lo: Flag::Lowered,
            saw_hi: Flag::Lowered,
        };
        match hir.kind() {
            HirKind::Class(Class::Bytes(cb)) => {
                for range in cb.ranges() {
                    if state.fold_range(range.start(), range.end()) == Flag::Lowered {
                        return 0;
                    }
                }
            }
            HirKind::Class(Class::Unicode(cu)) => {
                for range in cu.ranges() {
                    if range.end() > '\x7f' {
                        return 0;
                    }
                    let (Ok(lo_b), Ok(hi_b)) = (
                        u8::try_from(u32::from(range.start())),
                        u8::try_from(u32::from(range.end())),
                    ) else {
                        return 0;
                    };
                    if state.fold_range(lo_b, hi_b) == Flag::Lowered {
                        return 0;
                    }
                }
            }
            HirKind::Empty
            | HirKind::Literal(_)
            | HirKind::Look(_)
            | HirKind::Repetition(_)
            | HirKind::Capture(_)
            | HirKind::Concat(_)
            | HirKind::Alternation(_) => return 0,
        }
        if state.saw_lo == Flag::Raised && state.saw_hi == Flag::Raised {
            state.lower
        } else {
            0
        }
    }
}

/// Returns [`Flag::Raised`] if every byte in `bytes` is non-alphabetic ASCII.
fn is_ascii_non_alpha(bytes: &[u8]) -> Flag {
    for &byte in bytes {
        if !byte.is_ascii() || byte.is_ascii_alphabetic() {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

/// Reusable scratch state for extracting exact lowercase ASCII words from HIR subtrees.
struct CiWordExtractor<'a> {
    /// DFS worklist stack reused across alternatives and concatenation parts.
    stack: Vec<&'a Hir>,
    /// Output byte buffer accumulating the current lowercased ASCII word.
    buf: Vec<u8>,
}

impl<'a> CiWordExtractor<'a> {
    /// Creates an empty extractor with reusable scratch buffers.
    fn new() -> Self {
        Self {
            stack: Vec::new(),
            buf: Vec::new(),
        }
    }

    /// Appends one exact lowercase ASCII word matched case-insensitively by `hir` into `self.buf`.
    fn extract_word(&mut self, hir: &'a Hir) -> Flag {
        const STACK_RETAIN_CAP: usize = 64;
        self.stack.clear();
        if self.stack.capacity() > STACK_RETAIN_CAP {
            self.stack.shrink_to(STACK_RETAIN_CAP);
        }
        self.stack.push(hir);
        while let Some(node) = self.stack.pop() {
            let inner = regex_opt::unwrap_cap(node);
            match inner.kind() {
                HirKind::Literal(lit) => {
                    if is_ascii_non_alpha(&lit.0) == Flag::Raised {
                        self.buf.extend_from_slice(&lit.0);
                    } else {
                        return Flag::Lowered;
                    }
                }
                HirKind::Class(_) => {
                    let byte = AsciiCiLetterState::exact_byte(inner);
                    if byte != 0 {
                        self.buf.push(byte);
                    } else {
                        return Flag::Lowered;
                    }
                }
                HirKind::Concat(parts) => self.stack.extend(parts.iter().rev()),
                HirKind::Empty
                | HirKind::Look(_)
                | HirKind::Repetition(_)
                | HirKind::Capture(_)
                | HirKind::Alternation(_) => return Flag::Lowered,
            }
        }
        Flag::Raised
    }
}

/// Result of lowering a strictly-ASCII anchored case-insensitive regex into exact CI words.
pub(super) enum AnchoredCiWords {
    /// Pattern could not be represented as exact strictly-ASCII CI words.
    Absent,
    /// Lowercased ASCII words matched by the anchored pattern.
    Words(Vec<Box<[u8]>>),
}

/// Extracts exact strictly-ASCII CI words from an anchored `(?i)^(?:w1|w2)$` pattern.
pub(super) fn extract_anchored_ci_words(pat: &str) -> AnchoredCiWords {
    let Ok(hir) = regex_syntax::parse(pat) else {
        return AnchoredCiWords::Absent;
    };
    let HirKind::Concat(parts) = regex_opt::unwrap_cap(&hir).kind() else {
        return AnchoredCiWords::Absent;
    };
    let [first, body @ .., last] = parts.as_slice() else {
        return AnchoredCiWords::Absent;
    };
    if !matches!(first.kind(), HirKind::Look(Look::Start))
        || !matches!(last.kind(), HirKind::Look(Look::End))
        || body.is_empty()
    {
        return AnchoredCiWords::Absent;
    }
    let mut extractor = CiWordExtractor::new();
    if let [single] = body
        && let HirKind::Alternation(alts) = regex_opt::unwrap_cap(single).kind()
    {
        if alts.is_empty() || alts.len() > 64 {
            return AnchoredCiWords::Absent;
        }
        let mut words = Vec::with_capacity(alts.len());
        for alt in alts {
            extractor.buf.clear();
            if extractor.extract_word(alt) == Flag::Lowered || extractor.buf.is_empty() {
                return AnchoredCiWords::Absent;
            }
            words.push(extractor.buf.as_slice().into());
        }
        return AnchoredCiWords::Words(words);
    }
    for part in body {
        if extractor.extract_word(part) == Flag::Lowered {
            return AnchoredCiWords::Absent;
        }
    }
    if extractor.buf.is_empty() {
        AnchoredCiWords::Absent
    } else {
        AnchoredCiWords::Words(vec![extractor.buf.into_boxed_slice()])
    }
}

/// Returns [`Flag::Raised`] if every byte in `bytes` is lowercase or non-uppercase ASCII.
pub(super) fn is_ascii_no_upper(bytes: &[u8]) -> Flag {
    for &ch in bytes {
        if !ch.is_ascii() || ch.is_ascii_uppercase() {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

/// Returns [`Flag::Raised`] if every word in `byte_set` is ASCII without uppercase letters.
pub(super) fn byte_set_is_ascii_no_upper(byte_set: &[WordText]) -> Flag {
    for bytes in byte_set {
        if is_ascii_no_upper(bytes.as_ref().as_bytes()) == Flag::Lowered {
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
            && is_ascii_no_upper(bytes.as_ref().as_bytes()) == Flag::Raised =>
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
                expected: classify::fact_set(WordList(words.clone())),
            };
        }
    }
    if let CompiledRegex::Full(data) = re.as_ref()
        && let AnchoredCiWords::Words(words) = extract_anchored_ci_words(data.regex.as_str())
    {
        if let [single] = words.as_slice() {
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
            expected: CompiledFactConst::ByteSetCi(words.into_boxed_slice()),
        };
    }
    FactConstMatch::Found {
        slot,
        property: prop,
        operator: cmp,
        expected: CompiledFactConst::Regex(re.clone().into()),
    }
}
