//! HIR selectivity analysis and lowercase ASCII literal extraction for fused `RegexSet` chunks.

use super::fused_dispatch_literals;
use crate::direct_match::concepts::compiler_screening::types::{
    AnalyzedPattern, ChunkTier, FusedWordBuf, HirBoolStep, HirLeafPredicate, NodeExtract,
    PatternText,
};
use crate::direct_match::concepts::compiler_shape::types::CompilerBytes;
use crate::direct_match::concepts::vm_ir::schema::ClauseId;
use regex_syntax::ParserBuilder;
use regex_syntax::hir::{Class, Hir, HirKind};
use ryo_language::{Count, Flag};

/// Maximum number of extracted ASCII case-insensitive literals allowed per pattern.
const MAX_PATTERN_LITERALS: usize = 512;

/// Evaluates the leaf digit-requirement check for `Literal` and `Class` HIR nodes.
fn leaf_needs_digit(hir: &Hir) -> Flag {
    match hir.kind() {
        HirKind::Literal(lit) => {
            for &byte in &lit.0 {
                if byte.is_ascii_digit() {
                    return Flag::Raised;
                }
            }
            Flag::Lowered
        }
        HirKind::Class(Class::Bytes(cls)) => {
            if cls.ranges().is_empty() {
                return Flag::Lowered;
            }
            for range in cls.iter() {
                if range.start() < b'0' || range.end() > b'9' {
                    return Flag::Lowered;
                }
            }
            Flag::Raised
        }
        HirKind::Class(Class::Unicode(cls)) => {
            if cls.ranges().is_empty() {
                return Flag::Lowered;
            }
            for range in cls.iter() {
                let start = u32::from(range.start());
                let end = u32::from(range.end());
                let ok = (start >= 0x0030 && end <= 0x0039)
                    || (start >= 0x0640 && end <= 0x067F)
                    || (start >= 0x06C0 && end <= 0x06FF)
                    || (start >= 0x07C0 && end <= 0x1FFF)
                    || (start >= 0xA000 && end <= 0xAFFF)
                    || (start >= 0xF000 && end <= 0x3_FFFF);
                if !ok {
                    return Flag::Lowered;
                }
            }
            Flag::Raised
        }
        HirKind::Empty
        | HirKind::Look(_)
        | HirKind::Repetition(_)
        | HirKind::Capture(_)
        | HirKind::Concat(_)
        | HirKind::Alternation(_) => Flag::Lowered,
    }
}

/// Evaluates the leaf ASCII non-whitespace requirement check for `Literal` and `Class` HIR nodes.
fn leaf_needs_ascii_non_ws(hir: &Hir) -> Flag {
    match hir.kind() {
        HirKind::Literal(lit) => {
            for &byte in &lit.0 {
                if byte < 128 && !matches!(byte, b' ' | b'\t' | b'\n' | b'\r') {
                    return Flag::Raised;
                }
            }
            Flag::Lowered
        }
        HirKind::Class(Class::Bytes(cls)) => {
            for range in cls.iter() {
                let start = u32::from(range.start());
                let end = u32::from(range.end());
                let ok = start < 128
                    && end < 128
                    && !(start <= 9 && 9 <= end)
                    && !(start <= 10 && 10 <= end)
                    && !(start <= 13 && 13 <= end)
                    && !(start <= 32 && 32 <= end);
                if !ok {
                    return Flag::Lowered;
                }
            }
            Flag::Raised
        }
        HirKind::Class(Class::Unicode(cls)) => {
            for range in cls.iter() {
                let start = u32::from(range.start());
                let end = u32::from(range.end());
                let ok = start < 128
                    && end < 128
                    && !(start <= 9 && 9 <= end)
                    && !(start <= 10 && 10 <= end)
                    && !(start <= 13 && 13 <= end)
                    && !(start <= 32 && 32 <= end);
                if !ok {
                    return Flag::Lowered;
                }
            }
            Flag::Raised
        }
        HirKind::Empty
        | HirKind::Look(_)
        | HirKind::Repetition(_)
        | HirKind::Capture(_)
        | HirKind::Concat(_)
        | HirKind::Alternation(_) => Flag::Lowered,
    }
}

/// Evaluates an iterative AND/OR predicate over `root` using closed `predicate` for leaf nodes.
fn eval_hir_predicate(root: &Hir, predicate: HirLeafPredicate) -> Flag {
    let mut stack = Vec::with_capacity(16);
    stack.push(HirBoolStep::Eval(root));
    let mut vals: Vec<Flag> = Vec::with_capacity(16);
    while let Some(step) = stack.pop() {
        match step {
            HirBoolStep::Eval(hir) => match hir.kind() {
                HirKind::Empty | HirKind::Look(_) => vals.push(Flag::Lowered),
                HirKind::Literal(_) | HirKind::Class(_) => {
                    let hit = match predicate {
                        HirLeafPredicate::NeedsDigit => leaf_needs_digit(hir),
                        HirLeafPredicate::NeedsAsciiNonWs => leaf_needs_ascii_non_ws(hir),
                    };
                    vals.push(hit);
                }
                HirKind::Repetition(rep) => {
                    if rep.min >= 1 {
                        stack.push(HirBoolStep::Eval(&rep.sub));
                    } else {
                        vals.push(Flag::Lowered);
                    }
                }
                HirKind::Capture(cap) => stack.push(HirBoolStep::Eval(&cap.sub)),
                HirKind::Concat(subs) => {
                    if let Some((first, rest)) = subs.split_first() {
                        stack.extend(
                            rest.iter()
                                .rev()
                                .flat_map(|sub| [HirBoolStep::Or, HirBoolStep::Eval(sub)]),
                        );
                        stack.push(HirBoolStep::Eval(first));
                    } else {
                        vals.push(Flag::Lowered);
                    }
                }
                HirKind::Alternation(subs) => {
                    if let Some((first, rest)) = subs.split_first() {
                        stack.extend(
                            rest.iter()
                                .rev()
                                .flat_map(|sub| [HirBoolStep::And, HirBoolStep::Eval(sub)]),
                        );
                        stack.push(HirBoolStep::Eval(first));
                    } else {
                        vals.push(Flag::Lowered);
                    }
                }
            },
            HirBoolStep::Or => {
                let rhs = match vals.pop() {
                    Some(flag) => flag,
                    None => Flag::Lowered,
                };
                let lhs = match vals.pop() {
                    Some(flag) => flag,
                    None => Flag::Lowered,
                };
                vals.push(if lhs == Flag::Raised || rhs == Flag::Raised {
                    Flag::Raised
                } else {
                    Flag::Lowered
                });
            }
            HirBoolStep::And => {
                let rhs = match vals.pop() {
                    Some(flag) => flag,
                    None => Flag::Lowered,
                };
                let lhs = match vals.pop() {
                    Some(flag) => flag,
                    None => Flag::Lowered,
                };
                vals.push(if lhs == Flag::Raised && rhs == Flag::Raised {
                    Flag::Raised
                } else {
                    Flag::Lowered
                });
            }
        }
    }
    match vals.pop() {
        Some(flag) => flag,
        None => Flag::Lowered,
    }
}

/// Returns whether a literal is selective enough for an Aho-Corasick chunk prefilter.
fn is_usable_short_literal(word: CompilerBytes<'_>) -> Flag {
    if word.0.len() >= 2 {
        Flag::Raised
    } else if let [byte] = word.0
        && !byte.is_ascii_alphanumeric()
        && !byte.is_ascii_whitespace()
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Checks whether every word in `buf` is usable as a prefilter literal and returns its minimum length (`0` if unusable).
fn usable_literal_min_len(buf: &FusedWordBuf) -> Count {
    if buf.ends.is_empty() {
        return Count(0);
    }
    let mut start = 0_usize;
    let mut min_len = usize::MAX;
    for &end in &buf.ends {
        let word = match buf.data.0.get(start..end.0) {
            Some(slice) => slice,
            None => return Count(0),
        };
        start = end.0;
        if is_usable_short_literal(CompilerBytes(word)) == Flag::Lowered {
            return Count(0);
        }
        min_len = min_len.min(word.len());
    }
    Count(if min_len == usize::MAX { 0 } else { min_len })
}

/// Parses and classifies a clause's root regex into its selectivity tier and prefilter literals.
pub(super) fn analyze_pattern(pat: PatternText<'_>, cid: ClauseId) -> AnalyzedPattern<'_> {
    let raw_pat = match &pat {
        PatternText::Borrowed(borrowed) => borrowed.0,
        PatternText::Owned(owned) => owned.0.as_str(),
    };
    let Ok(hir) = ParserBuilder::new().utf8(false).build().parse(raw_pat) else {
        return AnalyzedPattern {
            pat,
            cid,
            tier: ChunkTier::General,
            ascii_non_ws: Flag::Lowered,
            needs_digit: Flag::Lowered,
            literals: fused_dispatch_literals::empty_word_buf(),
            folds: fused_dispatch_literals::lowered_folds(),
        };
    };
    let ascii_non_ws = eval_hir_predicate(&hir, HirLeafPredicate::NeedsAsciiNonWs);
    let needs_digit = eval_hir_predicate(&hir, HirLeafPredicate::NeedsDigit);
    if let NodeExtract::Exact(run) | NodeExtract::Required(run) =
        fused_dispatch_literals::extract_required_ascii_ci_literals(
            &hir,
            Count(MAX_PATTERN_LITERALS),
        )
    {
        let min_len = usable_literal_min_len(&run.words);
        if min_len.0 > 0 {
            let tier = if min_len.0 >= 3 {
                ChunkTier::AsciiLitLong
            } else {
                ChunkTier::AsciiLitShort
            };
            return AnalyzedPattern {
                pat,
                cid,
                tier,
                ascii_non_ws,
                needs_digit,
                literals: run.words,
                folds: run.folds,
            };
        }
    }
    let tier = if ascii_non_ws == Flag::Raised {
        ChunkTier::AsciiNonWs
    } else {
        ChunkTier::General
    };
    AnalyzedPattern {
        pat,
        cid,
        tier,
        ascii_non_ws,
        needs_digit,
        literals: fused_dispatch_literals::empty_word_buf(),
        folds: fused_dispatch_literals::lowered_folds(),
    }
}
