//! Pattern compilation, literal-gate extraction, and lock-free initialization.

use super::constants::{
    CLASS_CLOSE, CLASS_NEGATIONS, CLASS_OPEN, EMPTY_LITERAL, GATE_ALTERNATION, GLOBSTAR_PREFIX,
    UNSUPPORTED_GLOB_CHARS, WILDCARD_DELIMITERS,
};
use super::types::{
    CompiledMatcher, CompiledOutcome, CompiledPattern, GlobLiteral, GlobPatternText, PatternKey,
    PatternMatch, PatternMemo, PatternText, PatternValidity,
};
use crate::screen::concepts::compile::types::{PatternSlot, Polarity, WitnessProgram};
use regex::bytes::Regex;
use ryo_operators::{Compare, Function, LiteralText, PredicateOutcome, StepTest};
use ryo_symbols::{FrozenDictionary, Lookup as _, TextBytes};
use std::sync::{Arc, OnceLock};

/// Sub-service owning the injected `Compare` collaborator and thread-safe pattern memo.
#[derive(Debug)]
pub(crate) struct PatternCompiler<C> {
    /// Injected pattern comparison compiler.
    compare: C,
    /// Per-key lock-free initialization memo of compiled matchers.
    memo: PatternMemo,
}

impl<C> PatternCompiler<C>
where
    C: Compare,
{
    /// Constructs a pattern compiler owning its `Compare` collaborator and empty memo.
    #[must_use = "Store PatternCompiler inside WitnessCompiler to compile regex and glob patterns."]
    pub(crate) fn new(compare: C) -> Self {
        Self {
            compare,
            memo: PatternMemo::default(),
        }
    }

    /// Compiles one pattern key using the owned `Compare` collaborator.
    fn compile_key(&self, key: &PatternKey) -> CompiledOutcome {
        match key {
            PatternKey::Regex(text) => {
                let bytes = TextBytes::from(text.0.as_bytes());
                match self.compare.bind(Function::Matches, bytes) {
                    Ok(bound) => CompiledOutcome::Ready(Arc::new(CompiledMatcher::Regex(bound))),
                    Err(_) => CompiledOutcome::Refused,
                }
            }
            PatternKey::Globs(globs) => match self.compare.bind_globs(globs) {
                Ok(comparison) => {
                    let gate = build_literal_gate(globs);
                    CompiledOutcome::Ready(Arc::new(CompiledMatcher::Globs { comparison, gate }))
                }
                Err(_) => CompiledOutcome::Refused,
            },
            PatternKey::Bound { function, literal } => {
                let bytes = TextBytes::from(literal.0.as_bytes());
                match self.compare.bind(*function, bytes) {
                    Ok(bound) => CompiledOutcome::Ready(Arc::new(CompiledMatcher::Regex(bound))),
                    Err(_) => CompiledOutcome::Refused,
                }
            }
        }
    }

    /// Looks up or initializes the compiled matcher for `key`, releasing the memo lock before compiling.
    #[must_use = "Use the compiled pattern to evaluate witnesses or invalidate certificates."]
    pub(crate) fn compile(&self, key: &PatternKey) -> CompiledPattern {
        let slot = match self.memo.entries.lock() {
            Ok(mut guard) => {
                let entry = guard
                    .entry(key.clone())
                    .or_insert_with(|| Arc::new(OnceLock::new()));
                Arc::clone(entry)
            }
            Err(poisoned) => {
                let mut guard = poisoned.into_inner();
                let entry = guard
                    .entry(key.clone())
                    .or_insert_with(|| Arc::new(OnceLock::new()));
                Arc::clone(entry)
            }
        };
        let outcome = slot.get_or_init(|| self.compile_key(key)).clone();
        CompiledPattern { outcome }
    }
}

/// Extracts the longest required literal substring from a brace-free ASCII glob.
#[must_use = "Inspect the extracted literal to decide whether a fast gate can be built."]
pub(crate) fn required_literal(pattern: GlobPatternText<'_>) -> Option<GlobLiteral<'_>> {
    let glob = pattern.0;
    if !glob.is_ascii() || glob.contains(UNSUPPORTED_GLOB_CHARS) || glob.contains(GLOBSTAR_PREFIX) {
        return None;
    }
    let mut longest = EMPTY_LITERAL;
    let mut rest = glob;
    while !rest.is_empty() {
        let run_len = rest.find(WILDCARD_DELIMITERS).unwrap_or(rest.len());
        let (segment, after_segment) = rest.split_at_checked(run_len)?;
        if segment.len() > longest.len() {
            longest = segment;
        }
        rest = after_segment;
        if let Some(class_tail) = rest.strip_prefix(CLASS_OPEN) {
            let contents = class_tail
                .strip_prefix(CLASS_NEGATIONS)
                .unwrap_or(class_tail);
            if contents.starts_with(CLASS_CLOSE) {
                return None;
            }
            let (inside, tail) = contents.split_once(CLASS_CLOSE)?;
            if inside.is_empty() || inside.contains(CLASS_OPEN) {
                return None;
            }
            rest = tail;
        } else if rest.starts_with(CLASS_CLOSE) {
            return None;
        } else if let Some((_, tail)) = rest.split_at_checked(1_usize) {
            rest = tail;
        } else {
            break;
        }
    }
    if longest.is_empty() {
        None
    } else {
        Some(GlobLiteral(longest))
    }
}

/// Builds a combined literal-substring regex gate when every glob has a required literal.
fn build_literal_gate(patterns: &[LiteralText]) -> Option<Regex> {
    let mut branches = Vec::with_capacity(patterns.len());
    for pattern in patterns {
        let literal = required_literal(GlobPatternText(pattern.as_ref()))?;
        branches.push(regex::escape(literal.0));
    }
    if branches.is_empty() {
        return None;
    }
    branches.sort_unstable();
    branches.dedup();
    let joined = branches.join(GATE_ALTERNATION);
    let Ok(compiled) = Regex::new(&joined) else {
        return None;
    };
    Some(compiled)
}

/// Evaluates a byte slice against a compiled matcher, applying the literal gate before `holds`.
#[must_use = "Inspect the match result to decide whether a witness holds."]
pub(crate) fn matcher_holds(matcher: &CompiledMatcher, text: TextBytes<'_>) -> PatternMatch {
    let passed = match matcher {
        CompiledMatcher::Regex(comparison) => {
            ryo_operators::compare::service::holds(comparison, text) == PredicateOutcome::Holds
        }
        CompiledMatcher::Globs { comparison, gate } => {
            let gate_ok = gate
                .as_ref()
                .is_none_or(|regex| regex.is_match(text.into()));
            gate_ok
                && ryo_operators::compare::service::holds(comparison, text)
                    == PredicateOutcome::Holds
        }
    };
    if passed {
        PatternMatch::Matches
    } else {
        PatternMatch::Misses
    }
}

/// Evaluates a byte slice against a compiled pattern, returning `Unknown` for refused binds.
#[must_use = "Inspect the pattern match outcome to decide whether the witness holds."]
pub(crate) fn test_pattern(pattern: &CompiledPattern, text: TextBytes<'_>) -> PatternMatch {
    match &pattern.outcome {
        CompiledOutcome::Ready(matcher) => matcher_holds(matcher, text),
        CompiledOutcome::Refused => PatternMatch::Unknown,
    }
}

/// Reports whether a compiled pattern bound cleanly.
#[must_use = "Use validity to guard exact certificates that depend on this pattern."]
pub(crate) fn pattern_validity(pattern: &CompiledPattern) -> PatternValidity {
    match pattern.outcome {
        CompiledOutcome::Ready(_) => PatternValidity::Valid,
        CompiledOutcome::Refused => PatternValidity::Refused,
    }
}

/// Maximum number of alternatives expanded from a single brace group `{a,b,...}`.
const MAX_BRACE_ALTERNATIVES: usize = 128_usize;

/// Maximum number of vocabulary entries materialized from a compiled kind/field pattern.
pub(crate) const MAX_VOCAB_PATTERN_MATCHES: usize = 64_usize;

/// Extracts a [`PatternKey`] from a static `StepTest` when it uses glob, regex, or bound matching.
#[must_use = "Compile the returned PatternKey into the WitnessProgram pattern table."]
pub(crate) fn build_pattern_key(test: &StepTest, symbols: &FrozenDictionary) -> Option<PatternKey> {
    match test.function {
        Function::GlobAny => {
            let mut globs = Vec::with_capacity(test.literals.len());
            for &word in &test.literals {
                let raw: &[u8] = symbols.text(word).into();
                globs.push(LiteralText::from(String::from_utf8_lossy(raw).into_owned()));
            }
            if globs.is_empty() {
                None
            } else {
                Some(PatternKey::Globs(globs.into_boxed_slice()))
            }
        }
        Function::Matches => {
            let first = *test.literals.first()?;
            let raw: &[u8] = symbols.text(first).into();
            Some(PatternKey::Regex(PatternText(
                String::from_utf8_lossy(raw).into_owned().into_boxed_str(),
            )))
        }
        Function::StartsWith
        | Function::EndsWith
        | Function::NumericGreaterOrEqual
        | Function::NaturalLess
        | Function::FloatTextGreaterOrEqual => {
            let first = *test.literals.first()?;
            let raw: &[u8] = symbols.text(first).into();
            Some(PatternKey::Bound {
                function: test.function,
                literal: PatternText(String::from_utf8_lossy(raw).into_owned().into_boxed_str()),
            })
        }
        Function::Camel
        | Function::Concat
        | Function::IntegerSuccessor
        | Function::Kebab
        | Function::Lower
        | Function::Pascal
        | Function::Snake => None,
    }
}

/// Appends the exact finite set of literal spellings matched by a wildcard-free glob or a single
/// non-nested ASCII brace alternation `prefix{a,b}suffix` onto `out`.
///
/// Returns `Presence::Absent` (leaving `out` unchanged) when the glob uses wildcards
/// (`*`, `?`, `[`, `]`, `\`), unbalanced/nested braces, multiple brace groups, non-ASCII brace
/// syntax, invalid UTF-8, or more than `MAX_BRACE_ALTERNATIVES` branches.
#[must_use = "Inspect Presence to decide whether direct exact matching applies."]
pub(crate) fn push_plain_glob_bytes(
    raw: TextBytes<'_>,
    out: &mut Vec<PatternText>,
) -> ryo_tree::Presence {
    let bytes: &[u8] = raw.into();
    let has_meta = bytes
        .iter()
        .any(|&byte| matches!(byte, b'*' | b'?' | b'[' | b']' | b'{' | b'}' | b'\\'));
    if !has_meta {
        let Ok(text) = core::str::from_utf8(bytes) else {
            return ryo_tree::Presence::Absent;
        };
        out.push(PatternText(Box::from(text)));
        return ryo_tree::Presence::Present;
    }
    if !bytes.is_ascii()
        || bytes
            .iter()
            .any(|&byte| matches!(byte, b'*' | b'?' | b'[' | b']' | b'\\'))
    {
        return ryo_tree::Presence::Absent;
    }
    let Ok(text) = core::str::from_utf8(bytes) else {
        return ryo_tree::Presence::Absent;
    };
    let Some((prefix, after_open)) = text.split_once('{') else {
        return ryo_tree::Presence::Absent;
    };
    let Some((inside, suffix)) = after_open.split_once('}') else {
        return ryo_tree::Presence::Absent;
    };
    if inside.contains(['{', '}']) || suffix.contains(['{', '}']) {
        return ryo_tree::Presence::Absent;
    }
    let start_len = out.len();
    for alt in inside.split(',') {
        if out.len().saturating_sub(start_len) >= MAX_BRACE_ALTERNATIVES {
            out.truncate(start_len);
            return ryo_tree::Presence::Absent;
        }
        let mut combined = String::with_capacity(
            prefix
                .len()
                .saturating_add(alt.len())
                .saturating_add(suffix.len()),
        );
        combined.push_str(prefix);
        combined.push_str(alt);
        combined.push_str(suffix);
        out.push(PatternText(combined.into_boxed_str()));
    }
    if out.len() > start_len {
        ryo_tree::Presence::Present
    } else {
        ryo_tree::Presence::Absent
    }
}

/// Evaluates `pattern` directly against raw bytes, bypassing the tagged cache.
#[must_use = "Inspect PatternMatch to decide whether raw bytes matched, missed, or are unknown."]
pub(crate) fn match_bytes_direct(
    program: &WitnessProgram,
    pattern_slot: PatternSlot,
    bytes: TextBytes<'_>,
    polarity: Polarity,
) -> PatternMatch {
    let Some(pattern) = program.patterns.get(pattern_slot.0) else {
        return PatternMatch::Unknown;
    };
    match (test_pattern(pattern, bytes), polarity) {
        (PatternMatch::Unknown, _) => PatternMatch::Unknown,
        (PatternMatch::Matches, Polarity::Positive) => PatternMatch::Matches,
        (PatternMatch::Misses, Polarity::Positive) => PatternMatch::Misses,
    }
}
