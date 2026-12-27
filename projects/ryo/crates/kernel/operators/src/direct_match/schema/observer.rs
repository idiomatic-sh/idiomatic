//! Zero-cost compile-time observer traits eliminating runtime profiling branches on hot paths.

use super::{ClauseId, DirectHit, ExecutionProfile, MatcherBreakdown, Nanos, RuleOrdinal};
use ryo_language::{Count, Flag};

/// Zero-cost monomorphized observer for granular matcher sub-operation timing.
pub trait MatcherObserver {
    /// Whether timing instrumentation is enabled at compile time.
    const ACTIVE: Flag;

    /// Monotonic timestamp token (`()` for quiet ZST, `Nanos` for profiled).
    type Stamp: Copy;

    /// Construct a fresh zeroed matcher observer.
    fn empty() -> Self;

    /// Capture a start timestamp using `now_ns` (no-op for quiet ZST).
    fn stamp(&self, now_ns: impl FnOnce() -> u64) -> Self::Stamp;

    /// Record elapsed local-predicate nanoseconds.
    fn record_local(&mut self, start: Self::Stamp, now_ns: impl FnOnce() -> u64);

    /// Record elapsed child/field-axis nanoseconds.
    fn record_child(&mut self, start: Self::Stamp, now_ns: impl FnOnce() -> u64);

    /// Record elapsed descendant-axis nanoseconds.
    fn record_desc(&mut self, start: Self::Stamp, now_ns: impl FnOnce() -> u64);

    /// Record elapsed ancestor-axis nanoseconds.
    fn record_anc(&mut self, start: Self::Stamp, now_ns: impl FnOnce() -> u64);

    /// Record elapsed unkeyed sibling-axis nanoseconds.
    fn record_sib(&mut self, start: Self::Stamp, now_ns: impl FnOnce() -> u64);

    /// Record elapsed keyed sibling-axis nanoseconds.
    fn record_keyed_sib(&mut self, start: Self::Stamp, now_ns: impl FnOnce() -> u64);
}

/// Zero-sized quiet matcher observer whose hooks compile to empty no-ops.
#[derive(Clone, Copy, Debug)]
pub struct QuietMatcherObserver;

impl MatcherObserver for QuietMatcherObserver {
    const ACTIVE: Flag = Flag::Lowered;
    type Stamp = ();

    #[inline]
    fn empty() -> Self {
        Self
    }

    #[inline]
    fn stamp(&self, _now_ns: impl FnOnce() -> u64) {}

    #[inline]
    fn record_local(&mut self, _start: (), _now_ns: impl FnOnce() -> u64) {}

    #[inline]
    fn record_child(&mut self, _start: (), _now_ns: impl FnOnce() -> u64) {}

    #[inline]
    fn record_desc(&mut self, _start: (), _now_ns: impl FnOnce() -> u64) {}

    #[inline]
    fn record_anc(&mut self, _start: (), _now_ns: impl FnOnce() -> u64) {}

    #[inline]
    fn record_sib(&mut self, _start: (), _now_ns: impl FnOnce() -> u64) {}

    #[inline]
    fn record_keyed_sib(&mut self, _start: (), _now_ns: impl FnOnce() -> u64) {}
}

/// Owned per-node matcher breakdown observer used on the profiled path.
#[derive(Clone, Copy, Debug)]
pub struct OwnedMatcherObserver(pub MatcherBreakdown);

impl OwnedMatcherObserver {
    /// Construct an empty matcher breakdown observer.
    #[inline]
    #[must_use]
    pub const fn zero() -> Self {
        Self(MatcherBreakdown::empty())
    }

    /// Merge `other`'s accumulated nanosecond timings into `self`.
    #[inline]
    pub const fn merge(&mut self, other: Self) {
        self.0.local_ns += other.0.local_ns;
        self.0.child_ns += other.0.child_ns;
        self.0.desc_ns += other.0.desc_ns;
        self.0.anc_ns += other.0.anc_ns;
        self.0.sib_ns += other.0.sib_ns;
        self.0.keyed_sib_ns += other.0.keyed_sib_ns;
    }
}

impl MatcherObserver for OwnedMatcherObserver {
    const ACTIVE: Flag = Flag::Raised;
    type Stamp = Nanos;

    #[inline]
    fn empty() -> Self {
        Self::zero()
    }

    #[inline]
    fn stamp(&self, now_ns: impl FnOnce() -> u64) -> Nanos {
        Nanos(now_ns())
    }

    #[inline]
    fn record_local(&mut self, start: Nanos, now_ns: impl FnOnce() -> u64) {
        self.0.local_ns += now_ns().saturating_sub(start.0);
    }

    #[inline]
    fn record_child(&mut self, start: Nanos, now_ns: impl FnOnce() -> u64) {
        self.0.child_ns += now_ns().saturating_sub(start.0);
    }

    #[inline]
    fn record_desc(&mut self, start: Nanos, now_ns: impl FnOnce() -> u64) {
        self.0.desc_ns += now_ns().saturating_sub(start.0);
    }

    #[inline]
    fn record_anc(&mut self, start: Nanos, now_ns: impl FnOnce() -> u64) {
        self.0.anc_ns += now_ns().saturating_sub(start.0);
    }

    #[inline]
    fn record_sib(&mut self, start: Nanos, now_ns: impl FnOnce() -> u64) {
        self.0.sib_ns += now_ns().saturating_sub(start.0);
    }

    #[inline]
    fn record_keyed_sib(&mut self, start: Nanos, now_ns: impl FnOnce() -> u64) {
        self.0.keyed_sib_ns += now_ns().saturating_sub(start.0);
    }
}

/// Zero-cost monomorphized observer for per-file walk, trie, and matcher profiling.
pub trait ExecutionObserver {
    /// Whether profiling is enabled at compile time (constant-folded in hot loops).
    const PROFILED: Flag;

    /// Monotonic timestamp token (`()` for quiet ZST, `Nanos` for profiled).
    type Stamp: Copy;

    /// Per-node matcher observer type (`QuietMatcherObserver` vs `OwnedMatcherObserver`).
    type MatcherObs: MatcherObserver;

    /// Record that one file entered the canonical execution pipeline.
    fn on_file_seen(&mut self);

    /// Record that one file was screened out before parsing.
    fn on_file_screened_out(&mut self);

    /// Record that one file opened a native syntax tree.
    fn on_file_parsed(&mut self);

    /// Record final deduplicated emitted findings for one file.
    fn on_emitted_hits(&mut self, hits: &[DirectHit]);

    /// Capture a start timestamp using `now_ns`.
    fn stamp(&self, now_ns: impl FnOnce() -> u64) -> Self::Stamp;

    /// Construct a fresh per-node matcher observer.
    fn new_matcher_obs(&self) -> Self::MatcherObs;

    /// Record total wall time spent inside one walk pass.
    fn on_total_walk_end(&mut self, start: Self::Stamp, now_ns: impl FnOnce() -> u64);

    /// Record entry into an active AST node visit and return `start_stamp`.
    fn on_visit_enter(&mut self, kidx: Count, now_ns: impl FnOnce() -> u64) -> Self::Stamp;

    /// Record exit from an active AST node visit, flushing visitor time.
    fn on_visit_leave(&mut self, start: Self::Stamp, now_ns: impl FnOnce() -> u64);

    /// Merge accumulated per-pass matcher sub-operation timings into this execution observer.
    fn merge_matcher_obs(&mut self, obs: Self::MatcherObs);

    /// Record trie and fast-gate overhead after finishing candidate clauses on one node.
    fn on_node_loop_end(
        &mut self,
        start: Self::Stamp,
        kidx: Count,
        match_acc_ns: u64,
        now_ns: impl FnOnce() -> u64,
    );

    /// Record clause dispatch and return start timestamp before `match_root`.
    fn on_clause_start(
        &mut self,
        kidx: Count,
        rule: RuleOrdinal,
        cid: ClauseId,
        now_ns: impl FnOnce() -> u64,
    ) -> Self::Stamp;

    /// Record clause match duration and hit delta after `match_root`, returning elapsed nanoseconds.
    fn on_clause_end(
        &mut self,
        start: Self::Stamp,
        kidx: Count,
        rule: RuleOrdinal,
        cid: ClauseId,
        added: Count,
        now_ns: impl FnOnce() -> u64,
    ) -> u64;

    /// Record token-root elapsed time (both AST-owned and flat).
    fn on_tokens_end(&mut self, start: Self::Stamp, now_ns: impl FnOnce() -> u64);

    /// Record token-root hit dispatch and return start timestamp before `match_token_root`.
    fn on_token_hit_start(
        &mut self,
        kidx: Count,
        rule: RuleOrdinal,
        cid: ClauseId,
        now_ns: impl FnOnce() -> u64,
    ) -> Self::Stamp;

    /// Record token-root hit duration and hit delta after `match_token_root`.
    fn on_token_hit_end(
        &mut self,
        start: Self::Stamp,
        kidx: Count,
        rule: RuleOrdinal,
        cid: ClauseId,
        added: Count,
        now_ns: impl FnOnce() -> u64,
    );
}

/// Zero-sized quiet execution observer compiling all profiling hooks away completely.
#[derive(Clone, Copy, Debug)]
pub struct QuietObserver;

impl ExecutionObserver for QuietObserver {
    const PROFILED: Flag = Flag::Lowered;
    type Stamp = ();
    type MatcherObs = QuietMatcherObserver;

    #[inline]
    fn on_file_seen(&mut self) {}

    #[inline]
    fn on_file_screened_out(&mut self) {}

    #[inline]
    fn on_file_parsed(&mut self) {}

    #[inline]
    fn on_emitted_hits(&mut self, _hits: &[DirectHit]) {}

    #[inline]
    fn stamp(&self, _now_ns: impl FnOnce() -> u64) {}

    #[inline]
    fn new_matcher_obs(&self) -> QuietMatcherObserver {
        QuietMatcherObserver
    }

    #[inline]
    fn on_total_walk_end(&mut self, _start: (), _now_ns: impl FnOnce() -> u64) {}

    #[inline]
    fn on_visit_enter(&mut self, _kidx: Count, _now_ns: impl FnOnce() -> u64) {}

    #[inline]
    fn on_visit_leave(&mut self, _start: (), _now_ns: impl FnOnce() -> u64) {}

    #[inline]
    fn merge_matcher_obs(&mut self, _obs: QuietMatcherObserver) {}

    #[inline]
    fn on_node_loop_end(
        &mut self,
        _start: (),
        _kidx: Count,
        _match_acc_ns: u64,
        _now_ns: impl FnOnce() -> u64,
    ) {
    }

    #[inline]
    fn on_clause_start(
        &mut self,
        _kidx: Count,
        _rule: RuleOrdinal,
        _cid: ClauseId,
        _now_ns: impl FnOnce() -> u64,
    ) {
    }

    #[inline]
    fn on_clause_end(
        &mut self,
        _start: (),
        _kidx: Count,
        _rule: RuleOrdinal,
        _cid: ClauseId,
        _added: Count,
        _now_ns: impl FnOnce() -> u64,
    ) -> u64 {
        0
    }

    #[inline]
    fn on_tokens_end(&mut self, _start: (), _now_ns: impl FnOnce() -> u64) {}

    #[inline]
    fn on_token_hit_start(
        &mut self,
        _kidx: Count,
        _rule: RuleOrdinal,
        _cid: ClauseId,
        _now_ns: impl FnOnce() -> u64,
    ) {
    }

    #[inline]
    fn on_token_hit_end(
        &mut self,
        _start: (),
        _kidx: Count,
        _rule: RuleOrdinal,
        _cid: ClauseId,
        _added: Count,
        _now_ns: impl FnOnce() -> u64,
    ) {
    }
}

/// Increment a profiling counter vector at `idx`, growing it with zeroes if needed.
#[inline]
fn bump_idx(vec: &mut Vec<Count>, idx: Count, delta: Count) {
    if vec.len() <= idx.0 {
        vec.resize(idx.0 + 1, Count(0));
    }
    if let Some(slot) = vec.get_mut(idx.0) {
        slot.0 += delta.0;
    }
}

/// Merge per-axis matcher breakdown timings from `src` into `dst`.
#[inline]
const fn merge_breakdown(dst: &mut MatcherBreakdown, src: MatcherBreakdown) {
    dst.local_ns += src.local_ns;
    dst.child_ns += src.child_ns;
    dst.desc_ns += src.desc_ns;
    dst.anc_ns += src.anc_ns;
    dst.sib_ns += src.sib_ns;
    dst.keyed_sib_ns += src.keyed_sib_ns;
}

/// Accumulate nanosecond match duration into per-kind, per-rule, and per-clause profile buckets.
#[inline]
fn record_match_done(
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

/// Record one clause anchor dispatch in `prof`.
#[inline]
fn record_dispatch(prof: &mut ExecutionProfile, kidx: Count, rule: RuleOrdinal, cid: ClauseId) {
    prof.anchor_dispatches.0 += 1;
    bump_idx(&mut prof.per_kind_dispatches, kidx, Count(1));
    bump_idx(&mut prof.per_rule_dispatches, Count(rule.0), Count(1));
    bump_idx(&mut prof.per_clause_dispatches, Count(cid.0), Count(1));
}

/// Accumulate structural hit counts into `prof`.
#[inline]
fn record_hits(prof: &mut ExecutionProfile, rule: RuleOrdinal, cid: ClauseId, added: Count) {
    if added.0 > 0 {
        prof.structural_hits.0 += added.0;
        bump_idx(&mut prof.per_rule_hits, Count(rule.0), added);
        bump_idx(&mut prof.per_clause_hits, Count(cid.0), added);
    }
}

/// Active granular execution observer writing directly into a caller-owned `ExecutionProfile`.
#[derive(Debug)]
pub struct ProfiledObserver<'a>(pub &'a mut ExecutionProfile);

impl ExecutionObserver for ProfiledObserver<'_> {
    const PROFILED: Flag = Flag::Raised;
    type Stamp = Nanos;
    type MatcherObs = OwnedMatcherObserver;

    #[inline]
    fn on_file_seen(&mut self) {
        self.0.files_seen.0 += 1;
    }

    #[inline]
    fn on_file_screened_out(&mut self) {
        self.0.files_screened_out.0 += 1;
    }

    #[inline]
    fn on_file_parsed(&mut self) {
        self.0.files_parsed.0 += 1;
    }

    #[inline]
    fn on_emitted_hits(&mut self, hits: &[DirectHit]) {
        for hit in hits {
            self.0.emitted_hits.0 += 1;
            if self.0.per_rule_emitted.len() <= hit.rule.0 {
                self.0.per_rule_emitted.resize(hit.rule.0 + 1, Count(0));
            }
            if let Some(slot) = self.0.per_rule_emitted.get_mut(hit.rule.0) {
                slot.0 += 1;
            }
        }
    }

    #[inline]
    fn stamp(&self, now_ns: impl FnOnce() -> u64) -> Nanos {
        Nanos(now_ns())
    }

    #[inline]
    fn new_matcher_obs(&self) -> OwnedMatcherObserver {
        OwnedMatcherObserver::empty()
    }

    #[inline]
    fn on_total_walk_end(&mut self, start: Nanos, now_ns: impl FnOnce() -> u64) {
        self.0.walk.total_walk_ns += now_ns().saturating_sub(start.0);
    }

    #[inline]
    fn on_visit_enter(&mut self, kidx: Count, now_ns: impl FnOnce() -> u64) -> Nanos {
        let start = Nanos(now_ns());
        self.0.nodes_visited.0 += 1;
        bump_idx(&mut self.0.per_kind_nodes, kidx, Count(1));
        start
    }

    #[inline]
    fn on_visit_leave(&mut self, start: Nanos, now_ns: impl FnOnce() -> u64) {
        self.0.walk.visitor_ns += now_ns().saturating_sub(start.0);
    }

    #[inline]
    fn merge_matcher_obs(&mut self, obs: OwnedMatcherObserver) {
        merge_breakdown(&mut self.0.walk.matcher, obs.0);
    }

    #[inline]
    fn on_node_loop_end(
        &mut self,
        start: Nanos,
        kidx: Count,
        match_acc_ns: u64,
        now_ns: impl FnOnce() -> u64,
    ) {
        let tot = now_ns().saturating_sub(start.0);
        let gate = tot.saturating_sub(match_acc_ns);
        self.0.walk.hot_gate_ns += gate;
        if self.0.per_kind_gate_ns.len() <= kidx.0 {
            self.0.per_kind_gate_ns.resize(kidx.0 + 1, 0);
        }
        if let Some(slot) = self.0.per_kind_gate_ns.get_mut(kidx.0) {
            *slot += gate;
        }
    }

    #[inline]
    fn on_clause_start(
        &mut self,
        kidx: Count,
        rule: RuleOrdinal,
        cid: ClauseId,
        now_ns: impl FnOnce() -> u64,
    ) -> Nanos {
        record_dispatch(self.0, kidx, rule, cid);
        Nanos(now_ns())
    }

    #[inline]
    fn on_clause_end(
        &mut self,
        start: Nanos,
        kidx: Count,
        rule: RuleOrdinal,
        cid: ClauseId,
        added: Count,
        now_ns: impl FnOnce() -> u64,
    ) -> u64 {
        let dt = now_ns().saturating_sub(start.0);
        record_match_done(self.0, Nanos(dt), kidx, rule, cid);
        record_hits(self.0, rule, cid, added);
        dt
    }

    #[inline]
    fn on_tokens_end(&mut self, start: Nanos, now_ns: impl FnOnce() -> u64) {
        self.0.walk.token_root_ns += now_ns().saturating_sub(start.0);
    }

    #[inline]
    fn on_token_hit_start(
        &mut self,
        kidx: Count,
        rule: RuleOrdinal,
        cid: ClauseId,
        now_ns: impl FnOnce() -> u64,
    ) -> Nanos {
        record_dispatch(self.0, kidx, rule, cid);
        Nanos(now_ns())
    }

    #[inline]
    fn on_token_hit_end(
        &mut self,
        start: Nanos,
        kidx: Count,
        rule: RuleOrdinal,
        cid: ClauseId,
        added: Count,
        now_ns: impl FnOnce() -> u64,
    ) {
        let dt = now_ns().saturating_sub(start.0);
        record_match_done(self.0, Nanos(dt), kidx, rule, cid);
        record_hits(self.0, rule, cid, added);
    }
}
