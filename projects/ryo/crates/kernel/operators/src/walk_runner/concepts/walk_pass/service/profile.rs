//! Profiling helper functions for `WalkPassService`.

use super::super::types::PassClock;
use crate::direct_match::schema::{
    ClauseId, ExecutionProfile, MatcherBreakdown, MatcherTiming, Nanos, RuleOrdinal,
};
use ryo_language::Count;

/// Increment a profiling counter vector at `idx`, growing it with zeroes if needed.
#[inline]
pub(super) fn bump_idx(vec: &mut Vec<Count>, idx: Count, delta: Count) {
    if vec.len() <= idx.0 {
        vec.resize(idx.0 + 1, Count(0));
    }
    if let Some(slot) = vec.get_mut(idx.0) {
        slot.0 += delta.0;
    }
}

/// Accumulate nanosecond match duration into per-kind, per-rule, and per-clause profile buckets.
#[inline]
pub(super) fn record_match_done(
    prof: &mut ExecutionProfile,
    dt: Nanos,
    kidx: Count,
    rule: RuleOrdinal,
    cid: ClauseId,
) {
    prof.walk.match_root_ns += dt.0;
    if prof.per_kind_match_ns.len() <= kidx.0 {
        prof.per_kind_match_ns.resize(kidx.0 + 1, 0);
    }
    if let Some(slot) = prof.per_kind_match_ns.get_mut(kidx.0) {
        *slot += dt.0;
    }
    if let Some(slot) = prof.per_rule_ns.get_mut(rule.0) {
        *slot += dt.0;
    }
    if let Some(slot) = prof.per_clause_ns.get_mut(cid.0) {
        *slot += dt.0;
    }
}

/// Accumulate nanosecond fast-gate overhead for `kidx` into `prof`.
#[inline]
pub(super) fn record_gate_ns(prof: &mut ExecutionProfile, kidx: Count, gate: Nanos) {
    prof.walk.hot_gate_ns += gate.0;
    if prof.per_kind_gate_ns.len() <= kidx.0 {
        prof.per_kind_gate_ns.resize(kidx.0 + 1, 0);
    }
    if let Some(slot) = prof.per_kind_gate_ns.get_mut(kidx.0) {
        *slot += gate.0;
    }
}

/// Record one clause anchor dispatch in `prof`.
#[inline]
pub(super) fn record_dispatch(
    prof: &mut ExecutionProfile,
    kidx: Count,
    rule: RuleOrdinal,
    cid: ClauseId,
) {
    prof.anchor_dispatches.0 += 1;
    bump_idx(&mut prof.per_kind_dispatches, kidx, Count(1));
    bump_idx(&mut prof.per_rule_dispatches, Count(rule.0), Count(1));
    bump_idx(&mut prof.per_clause_dispatches, Count(cid.0), Count(1));
}

/// Accumulate structural hit counts into `prof`.
#[inline]
pub(super) fn record_hits(
    prof: &mut ExecutionProfile,
    rule: RuleOrdinal,
    cid: ClauseId,
    added: Count,
) {
    if added.0 > 0 {
        prof.structural_hits.0 += added.0;
        bump_idx(&mut prof.per_rule_hits, Count(rule.0), added);
        bump_idx(&mut prof.per_clause_hits, Count(cid.0), added);
    }
}

/// Borrow a `MatcherTiming` view from `clock`.
#[inline]
pub(super) fn clock_timing(clock: &mut PassClock) -> MatcherTiming<'_> {
    match clock {
        PassClock::Unobserved => MatcherTiming::Unobserved,
        PassClock::Recorded(bd) => MatcherTiming::Active(bd),
    }
}

/// Merge per-axis matcher breakdown timings from `src` into `dst`.
#[inline]
pub(super) fn merge_breakdown(dst: &mut MatcherBreakdown, src: MatcherBreakdown) {
    dst.local_ns += src.local_ns;
    dst.child_ns += src.child_ns;
    dst.desc_ns += src.desc_ns;
    dst.anc_ns += src.anc_ns;
    dst.sib_ns += src.sib_ns;
    dst.keyed_sib_ns += src.keyed_sib_ns;
}
