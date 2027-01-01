//! Helper enums and budgeted key structs for `.span(...)`, cross-file keys, and scalar predicates.

use super::super::ir_expr::types::InlinePred;
use super::super::ir_ids::types::TickCount;
use ryo::query::select::{KeyPair, MatchKey, MatchKeySide};

/// Which endpoint of `.span(start, end)` is being unpacked.
#[derive(Clone, Copy)]
pub(crate) enum SpanSide {
    /// Start bound (defaults to `SpanPoint::Start` for bare handle).
    Start,
    /// End bound (defaults to `SpanPoint::End` for bare handle).
    End,
}

/// Literal pattern comparison kind (`matches` vs `glob`).
#[derive(Clone, Copy)]
pub(crate) enum PatternPredKind {
    /// Linear-time regex match (`matches` / `excludes`).
    Regex,
    /// Glob match (`glob` / `not_glob`).
    Glob,
}

/// Dynamic affix comparison kind (`starts_with` vs `ends_with`).
#[derive(Clone, Copy)]
pub(crate) enum AffixPredKind {
    /// Prefix comparison (`starts_with` / `not_starts_with`).
    Prefix,
    /// Suffix comparison (`ends_with` / `not_ends_with`).
    Suffix,
}

/// Pre-checked compiled byte estimate and exact clause-level condition count for inline predicate kwargs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PredPreflightCost {
    /// Proportional native byte upper bound.
    pub(crate) bytes: TickCount,
    /// Exact clause-level condition count contributed by the preflighted predicate(s).
    pub(crate) conds: TickCount,
}

/// One unpacked inline predicate kwarg paired with its native byte footprint.
pub(crate) struct ParsedInlinePred {
    /// Unpacked inline predicate.
    pub(crate) pred: InlinePred,
    /// Proportional native byte footprint of cloned text, list, modifier, or expression payloads.
    pub(crate) payload_bytes: TickCount,
}

/// One unpacked grouping/graph key paired with its native expression byte footprint.
pub(crate) struct ParsedKeySide {
    /// Canonical key expression or property reference.
    pub(crate) side: MatchKeySide,
    /// Proportional native byte footprint of cloned expression literals.
    pub(crate) payload_bytes: TickCount,
}

/// Unpacked `by = ...` grouping keys paired with their cumulative native byte footprint.
pub(crate) struct ParsedByKeys {
    /// Canonical grouping keys.
    pub(crate) keys: Vec<MatchKeySide>,
    /// Proportional native byte footprint across all keys.
    pub(crate) payload_bytes: TickCount,
}

/// One unpacked `(left_expr, right_expr)` key pair with its native byte footprint.
pub(crate) struct ParsedKeyPair {
    /// Canonical cross-file key pair.
    pub(crate) pair: KeyPair,
    /// Proportional native byte footprint of both sides.
    pub(crate) payload_bytes: TickCount,
}

/// Unpacked `on = ...` cross-file match key paired with its cumulative native byte footprint.
pub(crate) struct ParsedMatchKeys {
    /// Canonical cross-file match key.
    pub(crate) key: MatchKey,
    /// Proportional native byte footprint across all key pairs.
    pub(crate) payload_bytes: TickCount,
}
