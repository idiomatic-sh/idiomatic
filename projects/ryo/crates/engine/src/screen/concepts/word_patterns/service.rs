//! Pattern compilation, literal-gate extraction, and synchronized one-time initialization.
use super::constants::{
    CLASS_CLOSE, CLASS_NEGATIONS, CLASS_OPEN, EMPTY_LITERAL, GATE_ALTERNATION, GLOBSTAR_PREFIX,
    UNSUPPORTED_GLOB_CHARS, WILDCARD_DELIMITERS,
};
use super::interface::WordPatternsServicePort;
use super::types::{
    CompiledMatcher, CompiledOutcome, CompiledPattern, GlobLiteral, GlobPatternText, PatternKey,
    PatternMatch, PatternText, PatternValidity,
};
use crate::screen::concepts::compile::types::{PatternSlot, Polarity, WitnessProgram};
use crate::screen::types::ScreenPoint;
use instrumentation::Instruments;
use regex::bytes::Regex;
use rustc_hash::FxHashMap;
use ryo_operators::compare::interface::CompareServicePort;
use ryo_operators::compare::types::Function;
use ryo_operators::compare::types::LiteralText;
use ryo_operators::compare::types::PredicateOutcome;
use ryo_operators::prepare::types::StepTest;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes};
use ryo_tree::tree_read::types::Presence;
use std::sync::{Arc, Mutex, OnceLock};

/// Maximum number of alternatives expanded from a single brace group `{a,b,...}`.
const MAX_BRACE_ALTERNATIVES: usize = 128_usize;

/// Extracts a [`PatternKey`] from a static `StepTest` when it uses glob, regex, or bound matching.
#[must_use = "Compile the returned PatternKey into the WitnessProgram pattern table."]
fn build_pattern_key(test: &StepTest, symbols: &FrozenDictionary) -> Option<PatternKey> {
    match test.function {
        Function::GlobAny => {
            let mut globs = Vec::with_capacity(test.literals.len());
            for &word in &test.literals {
                let raw: &[u8] = &symbols[word];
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
            let raw: &[u8] = &symbols[first];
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
            let raw: &[u8] = &symbols[first];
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
#[must_use = "Inspect Presence to decide whether direct exact matching applies."]
fn push_plain_glob_bytes(raw: TextBytes<'_>, out: &mut Vec<PatternText>) -> Presence {
    let bytes: &[u8] = raw.into();
    let has_meta = bytes
        .iter()
        .any(|&byte| matches!(byte, b'*' | b'?' | b'[' | b']' | b'{' | b'}' | b'\\'));
    if !has_meta {
        let Ok(text) = core::str::from_utf8(bytes) else {
            return Presence::Absent;
        };
        out.push(PatternText(Box::from(text)));
        return Presence::Present;
    }
    if !bytes.is_ascii()
        || bytes
            .iter()
            .any(|&byte| matches!(byte, b'*' | b'?' | b'[' | b']' | b'\\'))
    {
        return Presence::Absent;
    }
    let Ok(text) = core::str::from_utf8(bytes) else {
        return Presence::Absent;
    };
    let Some((prefix, after_open)) = text.split_once('{') else {
        return Presence::Absent;
    };
    let Some((inside, suffix)) = after_open.split_once('}') else {
        return Presence::Absent;
    };
    if inside.contains(['{', '}']) || suffix.contains(['{', '}']) {
        return Presence::Absent;
    }
    let start_len = out.len();
    for alt in inside.split(',') {
        if out.len().saturating_sub(start_len) >= MAX_BRACE_ALTERNATIVES {
            out.truncate(start_len);
            return Presence::Absent;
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
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Sub-service owning the injected `CompareServicePort` collaborator and thread-safe pattern memo.
#[derive(Debug)]
pub(super) struct WordPatternsService<C, I> {
    /// Recorder for compilation and memo retrieval.
    instruments: I,
    /// Injected pattern comparison compiler.
    compare: C,
    /// Mutex-guarded memo mapping each pattern key to its write-once compiled matcher.
    entries: Mutex<FxHashMap<PatternKey, Arc<OnceLock<CompiledOutcome>>>>,
}

impl<C, I> WordPatternsService<C, I>
where
    I: Instruments,
    C: CompareServicePort,
{
    /// Constructs a pattern compiler owning its `CompareServicePort` collaborator and empty memo.
    #[must_use = "Store the pattern compiler inside the witness compiler to compile regex and glob patterns."]
    pub(super) fn new(compare: C, instruments: I) -> Self {
        Self {
            instruments,
            compare,
            entries: Mutex::new(FxHashMap::default()),
        }
    }

    /// Compiles one pattern key using the owned `CompareServicePort` collaborator.
    fn matcher_holds(&self, matcher: &CompiledMatcher, text: TextBytes<'_>) -> PatternMatch {
        let passed = match matcher {
            CompiledMatcher::Regex(comparison) => {
                self.compare.holds(comparison, text) == PredicateOutcome::Holds
            }
            CompiledMatcher::Globs { comparison, gate } => {
                let gate_ok = gate
                    .as_ref()
                    .is_none_or(|regex| regex.is_match(text.into()));
                gate_ok && self.compare.holds(comparison, text) == PredicateOutcome::Holds
            }
            CompiledMatcher::SourceBytes(regex) => regex.is_match(text.into()),
        };
        if passed {
            PatternMatch::Matches
        } else {
            PatternMatch::Misses
        }
    }
    /// Bind one pattern without holding the memo lock.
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
            PatternKey::SourceBytes(text) => match Regex::new(text.0.as_ref()) {
                Ok(regex) => CompiledOutcome::Ready(Arc::new(CompiledMatcher::SourceBytes(regex))),
                Err(_) => CompiledOutcome::Refused,
            },
        }
    }
}

/// Extracts the longest required literal substring from a brace-free ASCII glob.
impl<'a> From<GlobPatternText<'a>> for Option<GlobLiteral<'a>> {
    fn from(pattern: GlobPatternText<'a>) -> Self {
        let glob = pattern.0;
        if !glob.is_ascii()
            || glob.contains(UNSUPPORTED_GLOB_CHARS)
            || glob.contains(GLOBSTAR_PREFIX)
        {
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
}

/// Builds a combined literal-substring regex gate when every glob has a required literal.
fn build_literal_gate(patterns: &[LiteralText]) -> Option<Regex> {
    let mut branches = Vec::with_capacity(patterns.len());
    for pattern in patterns {
        let literal = Option::<GlobLiteral<'_>>::from(GlobPatternText(pattern.as_ref()))?;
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

impl<C: CompareServicePort + Send + Sync, I: Instruments> WordPatternsServicePort
    for WordPatternsService<C, I>
{
    fn test_pattern(&self, pattern: &CompiledPattern, text: TextBytes<'_>) -> PatternMatch {
        match &pattern.outcome {
            CompiledOutcome::Ready(matcher) => self.matcher_holds(matcher, text),
            CompiledOutcome::Refused => PatternMatch::Unknown,
        }
    }
    fn match_bytes_direct(
        &self,
        program: &WitnessProgram,
        pattern_slot: PatternSlot,
        bytes: TextBytes<'_>,
        polarity: Polarity,
    ) -> PatternMatch {
        let Some(pattern) = program.patterns.get(pattern_slot.0) else {
            return PatternMatch::Unknown;
        };
        match (self.test_pattern(pattern, bytes), polarity) {
            (PatternMatch::Unknown, _) => PatternMatch::Unknown,
            (PatternMatch::Matches, Polarity::Positive) => PatternMatch::Matches,
            (PatternMatch::Misses, Polarity::Positive) => PatternMatch::Misses,
        }
    }
    fn compile(&self, key: &PatternKey) -> CompiledPattern {
        let start = self.instruments.enter(ScreenPoint::PreparePattern.into());
        let slot = match self.entries.lock() {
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
        self.instruments.leave(start, &[]);
        CompiledPattern { outcome }
    }
    fn build_pattern_key(&self, test: &StepTest, symbols: &FrozenDictionary) -> Option<PatternKey> {
        build_pattern_key(test, symbols)
    }
    fn push_plain_glob_bytes(&self, raw: TextBytes<'_>, out: &mut Vec<PatternText>) -> Presence {
        push_plain_glob_bytes(raw, out)
    }
}

impl From<&CompiledPattern> for PatternValidity {
    fn from(pattern: &CompiledPattern) -> Self {
        match pattern.outcome {
            CompiledOutcome::Ready(_) => Self::Valid,
            CompiledOutcome::Refused => Self::Refused,
        }
    }
}
