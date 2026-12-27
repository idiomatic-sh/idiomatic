//! HIR selectivity analysis and lowercase ASCII literal extraction for fused `RegexSet` chunks.

mod literals;

use self::literals::{WordBufExtract, extract_required_ascii_ci_literals};
use super::patterns::UnicodeFoldFlags;
use crate::direct_match::schema::ClauseId;
use regex_syntax::hir::{Class, Hir, HirKind};
use ryo_language::Flag;
use std::borrow::Cow;

/// Maximum number of extracted ASCII case-insensitive literals allowed per pattern.
const MAX_PATTERN_LITERALS: usize = 512;

/// Selectivity tier used to partition fused `RegexSet` chunks.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum ChunkTier {
    /// Required ASCII literals with minimum length `>= 3` (highest SIMD selectivity).
    AsciiLitLong = 0,
    /// Required ASCII literals with minimum length `1..=2`.
    AsciiLitShort = 1,
    /// Requires at least one ASCII non-whitespace byte, no bounded literal set.
    AsciiNonWs = 2,
    /// General regex (may match non-ASCII / whitespace-only inputs).
    General = 3,
}

/// Iterative post-order step for evaluating AND/OR boolean predicates over HIR trees.
enum HirBoolStep<'a> {
    /// Evaluate `hir` and push its `Flag` result onto the value stack.
    Eval(&'a Hir),
    /// Pop two `Flag` values and push their logical OR (`Concat` semantics).
    Or,
    /// Pop two `Flag` values and push their logical AND (`Alternation` semantics).
    And,
}

/// Evaluates an iterative AND/OR predicate over `root` using `leaf` for `Literal`/`Class` nodes.
fn eval_hir_predicate<F>(root: &Hir, leaf: F) -> Flag
where
    F: Fn(&Hir) -> Flag,
{
    let mut stack = Vec::with_capacity(16);
    stack.push(HirBoolStep::Eval(root));
    let mut vals: Vec<Flag> = Vec::with_capacity(16);
    while let Some(step) = stack.pop() {
        match step {
            HirBoolStep::Eval(hir) => match hir.kind() {
                HirKind::Empty | HirKind::Look(_) => vals.push(Flag::Lowered),
                HirKind::Literal(_) | HirKind::Class(_) => vals.push(leaf(hir)),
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
                let rhs = vals.pop().unwrap_or(Flag::Lowered);
                let lhs = vals.pop().unwrap_or(Flag::Lowered);
                vals.push(if lhs == Flag::Raised || rhs == Flag::Raised {
                    Flag::Raised
                } else {
                    Flag::Lowered
                });
            }
            HirBoolStep::And => {
                let rhs = vals.pop().unwrap_or(Flag::Lowered);
                let lhs = vals.pop().unwrap_or(Flag::Lowered);
                vals.push(if lhs == Flag::Raised && rhs == Flag::Raised {
                    Flag::Raised
                } else {
                    Flag::Lowered
                });
            }
        }
    }
    vals.pop().unwrap_or(Flag::Lowered)
}

/// Returns [`Flag::Raised`] if every scalar in `start..=end` encodes to a UTF-8 leading byte in
/// ASCII `'0'..='9'` or `{0xD9, 0xDB, 0xDF, 0xE0, 0xE1, 0xEA, 0xEF, 0xF0}` (all `\p{Nd}` prefixes).
const fn unicode_range_all_digit_first_bytes(start: u32, end: u32) -> Flag {
    let ok = (start >= 0x0030 && end <= 0x0039)
        || (start >= 0x0640 && end <= 0x067F)
        || (start >= 0x06C0 && end <= 0x06FF)
        || (start >= 0x07C0 && end <= 0x1FFF)
        || (start >= 0xA000 && end <= 0xAFFF)
        || (start >= 0xF000 && end <= 0x3_FFFF);
    if ok { Flag::Raised } else { Flag::Lowered }
}

/// Evaluates the leaf digit-requirement check for `Literal` and `Class` HIR nodes.
fn leaf_needs_digit(hir: &Hir) -> Flag {
    let ok = match hir.kind() {
        HirKind::Literal(lit) => lit.0.iter().any(u8::is_ascii_digit),
        HirKind::Class(Class::Bytes(cls)) => {
            !cls.ranges().is_empty()
                && cls
                    .iter()
                    .all(|range| range.start() >= b'0' && range.end() <= b'9')
        }
        HirKind::Class(Class::Unicode(cls)) => {
            !cls.ranges().is_empty()
                && cls.iter().all(|range| {
                    unicode_range_all_digit_first_bytes(
                        u32::from(range.start()),
                        u32::from(range.end()),
                    ) == Flag::Raised
                })
        }
        HirKind::Empty
        | HirKind::Look(_)
        | HirKind::Repetition(_)
        | HirKind::Capture(_)
        | HirKind::Concat(_)
        | HirKind::Alternation(_) => false,
    };
    if ok { Flag::Raised } else { Flag::Lowered }
}

/// Whether every match of `hir` must contain at least one decimal digit (ASCII `0..=9` or Unicode `\p{Nd}`).
fn hir_needs_digit(hir: &Hir) -> Flag {
    eval_hir_predicate(hir, leaf_needs_digit)
}

/// Returns [`Flag::Raised`] if every code point in `start..=end` is ASCII and not whitespace.
const fn range_is_ascii_non_ws(start: u32, end: u32) -> Flag {
    let ok = start < 128
        && end < 128
        && !(start <= 9 && 9 <= end)
        && !(start <= 10 && 10 <= end)
        && !(start <= 13 && 13 <= end)
        && !(start <= 32 && 32 <= end);
    if ok { Flag::Raised } else { Flag::Lowered }
}

/// Evaluates the leaf ASCII non-whitespace requirement check for `Literal` and `Class` HIR nodes.
fn leaf_needs_ascii_non_ws(hir: &Hir) -> Flag {
    let is_ascii_non_ws = |byte: u8| byte < 128 && !matches!(byte, b' ' | b'\t' | b'\n' | b'\r');
    let ok = match hir.kind() {
        HirKind::Literal(lit) => lit.0.iter().copied().any(is_ascii_non_ws),
        HirKind::Class(Class::Bytes(cls)) => cls.iter().all(|range| {
            range_is_ascii_non_ws(u32::from(range.start()), u32::from(range.end())) == Flag::Raised
        }),
        HirKind::Class(Class::Unicode(cls)) => cls.iter().all(|range| {
            range_is_ascii_non_ws(u32::from(range.start()), u32::from(range.end())) == Flag::Raised
        }),
        HirKind::Empty
        | HirKind::Look(_)
        | HirKind::Repetition(_)
        | HirKind::Capture(_)
        | HirKind::Concat(_)
        | HirKind::Alternation(_) => false,
    };
    if ok { Flag::Raised } else { Flag::Lowered }
}

/// Returns whether every match of `hir` must contain at least one ASCII non-whitespace byte.
fn hir_needs_ascii_non_ws(hir: &Hir) -> Flag {
    eval_hir_predicate(hir, leaf_needs_ascii_non_ws)
}

/// Returns whether a literal is selective enough for an Aho-Corasick chunk prefilter.
fn is_usable_short_literal(word: &[u8]) -> Flag {
    if word.len() >= 2 {
        Flag::Raised
    } else if let [byte] = word
        && !byte.is_ascii_alphanumeric()
        && !byte.is_ascii_whitespace()
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Pattern metadata extracted prior to fused chunk sorting and packing.
pub(super) struct AnalyzedPattern<'a> {
    /// Original or synthesized byte-regex pattern string.
    pub(super) pat: Cow<'a, str>,
    /// Clause ordinal owning this pattern.
    pub(super) cid: ClauseId,
    /// Assigned selectivity tier.
    pub(super) tier: ChunkTier,
    /// Whether every match requires an ASCII non-whitespace byte.
    pub(super) ascii_non_ws: Flag,
    /// Whether every match requires a decimal digit.
    pub(super) needs_digit: Flag,
    /// Extracted lowercase ASCII prefilter literals, if any.
    pub(super) literals: Vec<Box<[u8]>>,
    /// Unicode fold flags required by `literals`.
    pub(super) folds: UnicodeFoldFlags,
}

/// Parses and classifies a clause's root regex into its selectivity tier and prefilter literals.
pub(super) fn analyze_pattern(pat: Cow<'_, str>, cid: ClauseId) -> AnalyzedPattern<'_> {
    let Ok(hir) = regex_syntax::ParserBuilder::new()
        .utf8(false)
        .build()
        .parse(pat.as_ref())
    else {
        return AnalyzedPattern {
            pat,
            cid,
            tier: ChunkTier::General,
            ascii_non_ws: Flag::Lowered,
            needs_digit: Flag::Lowered,
            literals: Vec::new(),
            folds: UnicodeFoldFlags::lowered(),
        };
    };
    let ascii_non_ws = hir_needs_ascii_non_ws(&hir);
    let needs_digit = hir_needs_digit(&hir);
    let mut folds = UnicodeFoldFlags::lowered();
    if let WordBufExtract::Words(lit_buf) =
        extract_required_ascii_ci_literals(&hir, MAX_PATTERN_LITERALS, &mut folds)
    {
        let lits = lit_buf.into_boxed_words();
        if !lits.is_empty()
            && lits
                .iter()
                .all(|word| is_usable_short_literal(word.as_ref()) == Flag::Raised)
        {
            let min_len = lits.iter().map(|word| word.len()).min().unwrap_or(0);
            let tier = if min_len >= 3 {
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
                literals: lits,
                folds,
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
        literals: Vec::new(),
        folds: UnicodeFoldFlags::lowered(),
    }
}
