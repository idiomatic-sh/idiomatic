//! Pattern memoization types, keys, and compiled matchers.
use regex::bytes::Regex;
use rustc_hash::FxHashMap;
use ryo_operators::compare::types::BoundComparison;
use ryo_operators::compare::types::Function;
use ryo_operators::compare::types::LiteralText;
use std::sync::{Arc, Mutex, OnceLock};

/// Owned text of a regular expression pattern.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PatternText(pub Box<str>);

/// Key identifying a distinct compiled regex, ordered glob disjunction, or bound text predicate.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum PatternKey {
    /// A single regular expression pattern.
    Regex(PatternText),
    /// An ordered list of glob patterns bound once through `CompareServicePort::bind_globs`.
    Globs(Box<[LiteralText]>),
    /// A scalar text predicate bound through `CompareServicePort::bind` (`StartsWith`, `EndsWith`, `NumericGreaterOrEqual`, etc.).
    Bound {
        /// Predicate function bound by `CompareServicePort::bind`.
        function: Function,
        /// Right-hand literal text operand.
        literal: PatternText,
    },
}

/// A compiled pattern matcher ready for repeated byte-slice checks.
#[derive(Debug)]
pub enum CompiledMatcher {
    /// A bound regular expression comparison.
    Regex(BoundComparison),
    /// A bound glob disjunction fronted by an optional literal-substring gate.
    Globs {
        /// The bound glob disjunction from `CompareServicePort::bind_globs`.
        comparison: BoundComparison,
        /// Optional literal-substring gate that fast-rejects non-matching inputs.
        gate: Option<Regex>,
    },
}

/// Outcome of compiling one pattern key.
#[derive(Clone, Debug)]
pub enum CompiledOutcome {
    /// Compiled matcher ready for testing.
    Ready(Arc<CompiledMatcher>),
    /// Pattern binding failed; both polarities must remain possible and certificates invalid.
    Refused,
}

/// Thread-safe memo of compiled regexes and grouped glob lists.
#[derive(Debug, Default)]
pub(crate) struct PatternMemo {
    /// Map from distinct pattern key to its per-key initialization cell.
    pub entries: Mutex<FxHashMap<PatternKey, Arc<OnceLock<CompiledOutcome>>>>,
}

/// Compiled pattern held inside an immutable witness program.
#[derive(Clone, Debug)]
pub struct CompiledPattern {
    /// Compiled result, or `Refused` when binding failed.
    pub outcome: CompiledOutcome,
}

/// Borrowed required literal extracted from a brace-free glob.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GlobLiteral<'a>(pub &'a str);

/// Borrowed glob pattern text inspected for a required literal run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GlobPatternText<'a>(pub &'a str);

/// Result of testing a byte slice against a compiled pattern.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PatternMatch {
    /// The input matched the pattern.
    Matches,
    /// The input did not match the pattern.
    Misses,
    /// The pattern was refused at bind time; either polarity remains possible.
    Unknown,
}

/// Whether a compiled pattern is usable for exact proofs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PatternValidity {
    /// Pattern bound successfully.
    Valid,
    /// Pattern binding was refused.
    Refused,
}
