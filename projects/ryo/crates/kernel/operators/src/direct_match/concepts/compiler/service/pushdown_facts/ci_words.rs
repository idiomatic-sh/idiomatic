//! Anchored case-insensitive ASCII word extraction for regex fact pushdown.

use super::super::regex_opt;
use regex_syntax::hir::{Class, Hir, HirKind, Look};
use ryo_language::Flag;

/// Accumulator verifying that an ASCII character class matches both cases of one letter.
struct AsciiCiLetterState {
    /// Tracked lowercase ASCII letter byte, or `0` before the first letter is seen.
    lower: u8,
    /// Whether the lowercase variant has been observed.
    saw_lo: Flag,
    /// Whether the uppercase variant has been observed.
    saw_hi: Flag,
}

/// Folds an inclusive ASCII byte range into `state`, returning [`Flag::Lowered`] on mismatch.
fn fold_ascii_ci_range(lo_b: u8, hi_b: u8, state: &mut AsciiCiLetterState) -> Flag {
    for byte in lo_b..=hi_b {
        if !byte.is_ascii_alphabetic() {
            return Flag::Lowered;
        }
        let lo = byte.to_ascii_lowercase();
        if state.lower == 0 {
            state.lower = lo;
        } else if state.lower != lo {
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
fn exact_ascii_ci_byte(hir: &Hir) -> u8 {
    let mut state = AsciiCiLetterState {
        lower: 0,
        saw_lo: Flag::Lowered,
        saw_hi: Flag::Lowered,
    };
    match hir.kind() {
        HirKind::Class(Class::Bytes(cb)) => {
            for range in cb.ranges() {
                if fold_ascii_ci_range(range.start(), range.end(), &mut state) == Flag::Lowered {
                    return 0;
                }
            }
        }
        HirKind::Class(Class::Unicode(cu)) => {
            for range in cu.ranges() {
                if range.end() > '\x7f' {
                    return 0;
                }
                let lo_b = u8::try_from(u32::from(range.start())).unwrap_or(0);
                let hi_b = u8::try_from(u32::from(range.end())).unwrap_or(0);
                if fold_ascii_ci_range(lo_b, hi_b, &mut state) == Flag::Lowered {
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

/// Returns [`Flag::Raised`] if every byte in `bytes` is non-alphabetic ASCII.
fn is_ascii_non_alpha(bytes: &[u8]) -> Flag {
    if bytes
        .iter()
        .all(|byte| byte.is_ascii() && !byte.is_ascii_alphabetic())
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Extracts a single exact lowercase ASCII word matched case-insensitively by `hir`.
fn extract_exact_ascii_ci_word(hir: &Hir, out: &mut Vec<u8>) -> Flag {
    let mut stack = vec![hir];
    while let Some(node) = stack.pop() {
        let inner = regex_opt::unwrap_cap(node);
        match inner.kind() {
            HirKind::Literal(lit) => {
                if is_ascii_non_alpha(&lit.0) == Flag::Raised {
                    out.extend_from_slice(&lit.0);
                } else {
                    return Flag::Lowered;
                }
            }
            HirKind::Class(_) => {
                let byte = exact_ascii_ci_byte(inner);
                if byte != 0 {
                    out.push(byte);
                } else {
                    return Flag::Lowered;
                }
            }
            HirKind::Concat(parts) => stack.extend(parts.iter().rev()),
            HirKind::Empty
            | HirKind::Look(_)
            | HirKind::Repetition(_)
            | HirKind::Capture(_)
            | HirKind::Alternation(_) => return Flag::Lowered,
        }
    }
    Flag::Raised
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
    if let [single] = body
        && let HirKind::Alternation(alts) = regex_opt::unwrap_cap(single).kind()
    {
        if alts.is_empty() || alts.len() > 64 {
            return AnchoredCiWords::Absent;
        }
        let mut words = Vec::with_capacity(alts.len());
        let mut buf = Vec::new();
        for alt in alts {
            buf.clear();
            if extract_exact_ascii_ci_word(alt, &mut buf) == Flag::Lowered || buf.is_empty() {
                return AnchoredCiWords::Absent;
            }
            words.push(buf.as_slice().into());
        }
        return AnchoredCiWords::Words(words);
    }
    let mut buf = Vec::new();
    for part in body {
        if extract_exact_ascii_ci_word(part, &mut buf) == Flag::Lowered {
            return AnchoredCiWords::Absent;
        }
    }
    if buf.is_empty() {
        AnchoredCiWords::Absent
    } else {
        AnchoredCiWords::Words(vec![buf.into_boxed_slice()])
    }
}
