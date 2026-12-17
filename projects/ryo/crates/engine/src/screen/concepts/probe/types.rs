//! Pattern inputs and decisions for witness probes.
use crate::screen::concepts::compile::types::{PatternSlot, Polarity};
use crate::screen::concepts::witness_run::types::PreparedTagProbe;
use crate::screen::concepts::word_patterns::types::{CompiledPattern, PatternMatch};
use crate::screen::types::{ParseRecovery, Verdict};
use ryo_relations::catalog::types::Relation;
use ryo_symbols::lookup::types::TextId;

/// Outcome of pre-witness row-guard checks for a single binding.
pub(crate) enum GuardDecision {
    /// Binding already has a final verdict (`Skip`, `Run`, or `DeferredEmpty`).
    Resolved(Verdict),
    /// Binding proceeds to witness evaluation.
    Evaluate,
}

/// Pre-fetched file guard snapshot hoisted once per checks pass.
pub(crate) struct GuardContext<'a> {
    /// Relations currently recorded as partial in this file.
    pub(crate) partials: &'a [Relation],
    /// Parse recovery state of this file.
    pub(crate) parse: ParseRecovery,
}

/// Bundled pattern slot and polarity passed to cached word-matching helpers.
#[derive(Clone, Copy, Debug)]
pub struct PatternCheck {
    /// Compiled pattern slot inside `WitnessProgram::patterns`.
    pub slot: PatternSlot,
    /// Required match polarity.
    pub polarity: Polarity,
}

/// Last tested `(word, hit)` cached in a register across tight word loops.
#[derive(Clone, Copy)]
pub(crate) struct LastWordHit {
    /// Word identifier tested on the previous iteration.
    pub word: TextId,
    /// Match result for `word`.
    pub hit: PatternMatch,
}

/// Pre-fetched compiled pattern handle for tight word-matching loops.
#[derive(Clone, Copy, Debug)]
pub struct CompiledWordMatcher<'a> {
    /// Precomputed cache probe state for `(scope_tag, pattern_slot)`.
    pub prepared: PreparedTagProbe,
    /// Required match polarity.
    pub polarity: Polarity,
    /// Borrowed compiled pattern.
    pub pattern: &'a CompiledPattern,
}
