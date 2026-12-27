//! Static zero-flag quiet and profiled observers for `walk_pass::service::visit`.

use super::super::profile::{
    bump_idx, clock_timing, merge_breakdown, record_dispatch, record_gate_ns, record_hits,
    record_match_done,
};
use super::super::{PassClock, PassStamp, WalkPassReader, WalkPassService};
use crate::direct_match::concepts::screener::interface::ScreenerServicePort;
use crate::direct_match::concepts::token_roots::interface::TokenRootsServicePort;
use crate::direct_match::schema::{ClauseId, MatcherTiming, Nanos, RuleOrdinal};
use crate::walk_runner::types::WalkProfile;
use instrumentation::Instruments;
use ryo_language::Count;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;

/// Static compile-time observer eliminating runtime profiling branches on the quiet hot path.
pub(super) trait WalkPassObserver {
    /// Capture entry timestamp and matcher clock at the start of an active node visit.
    fn on_visit_enter<Sc, Tr, I, T, MS, TDS>(
        reader: &mut WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, MS, TDS>,
        kidx: Count,
    ) -> (PassStamp, PassClock)
    where
        Sc: ScreenerServicePort,
        Tr: TokenRootsServicePort,
        I: Instruments,
        T: SyntaxTreeServicePort;

    /// Flush visitor timing and matcher breakdown at the end of an active node visit.
    fn on_visit_leave<Sc, Tr, I, T, MS, TDS>(
        reader: &mut WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, MS, TDS>,
        started: PassStamp,
        matcher_clock: PassClock,
    ) where
        Sc: ScreenerServicePort,
        Tr: TokenRootsServicePort,
        I: Instruments,
        T: SyntaxTreeServicePort;

    /// Capture timestamp before trie dispatch for node-root clauses.
    fn on_node_loop_start<Sc, Tr, I, T, MS, TDS>(
        reader: &WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, MS, TDS>,
    ) -> PassStamp
    where
        Sc: ScreenerServicePort,
        Tr: TokenRootsServicePort,
        I: Instruments,
        T: SyntaxTreeServicePort;

    /// Record trie/fast-gate nanoseconds after all candidate clauses finish on one node.
    fn on_node_loop_end<Sc, Tr, I, T, MS, TDS>(
        reader: &mut WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, MS, TDS>,
        started: PassStamp,
        kidx: Count,
        match_acc_ns: u64,
    ) where
        Sc: ScreenerServicePort,
        Tr: TokenRootsServicePort,
        I: Instruments,
        T: SyntaxTreeServicePort;

    /// Record clause dispatch and capture `(before_hits, start_stamp)` before `match_root`.
    fn on_clause_start<Sc, Tr, I, T, MS, TDS>(
        reader: &mut WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, MS, TDS>,
        kidx: Count,
        rule: RuleOrdinal,
        cid: ClauseId,
    ) -> (usize, PassStamp)
    where
        Sc: ScreenerServicePort,
        Tr: TokenRootsServicePort,
        I: Instruments,
        T: SyntaxTreeServicePort;

    /// Record clause elapsed duration and hit delta after `match_root`, returning elapsed nanoseconds.
    fn on_clause_end<Sc, Tr, I, T, MS, TDS>(
        reader: &mut WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, MS, TDS>,
        before_hits: usize,
        started: PassStamp,
        kidx: Count,
        rule: RuleOrdinal,
        cid: ClauseId,
    ) -> u64
    where
        Sc: ScreenerServicePort,
        Tr: TokenRootsServicePort,
        I: Instruments,
        T: SyntaxTreeServicePort;

    /// Borrow a `MatcherTiming` sink backed by `clock`.
    fn matcher_timing(clock: &mut PassClock) -> MatcherTiming<'_>;

    /// Capture token-root timestamp and breakdown clock.
    fn on_tokens_start<Sc, Tr, I, T, MS, TDS>(
        reader: &WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, MS, TDS>,
    ) -> (PassStamp, PassClock)
    where
        Sc: ScreenerServicePort,
        Tr: TokenRootsServicePort,
        I: Instruments,
        T: SyntaxTreeServicePort;

    /// Record token-root elapsed nanoseconds and merge `tok_clock` into `matcher_clock`.
    fn on_tokens_end<Sc, Tr, I, T, MS, TDS>(
        reader: &mut WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, MS, TDS>,
        started: PassStamp,
        tok_clock: PassClock,
        matcher_clock: PassClock,
    ) -> PassClock
    where
        Sc: ScreenerServicePort,
        Tr: TokenRootsServicePort,
        I: Instruments,
        T: SyntaxTreeServicePort;

    /// Record token-root hit dispatch and capture `(before_hits, start_stamp)` before `match_token_root`.
    fn on_token_hit_start<Sc, Tr, I, T, MS, TDS>(
        reader: &mut WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, MS, TDS>,
        kidx: Count,
        rule: RuleOrdinal,
        cid: ClauseId,
    ) -> (usize, PassStamp)
    where
        Sc: ScreenerServicePort,
        Tr: TokenRootsServicePort,
        I: Instruments,
        T: SyntaxTreeServicePort;

    /// Record token-root hit duration and hit delta after `match_token_root`.
    fn on_token_hit_end<Sc, Tr, I, T, MS, TDS>(
        reader: &mut WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, MS, TDS>,
        before_hits: usize,
        started: PassStamp,
        kidx: Count,
        rule: RuleOrdinal,
        cid: ClauseId,
    ) where
        Sc: ScreenerServicePort,
        Tr: TokenRootsServicePort,
        I: Instruments,
        T: SyntaxTreeServicePort;
}

/// Zero-overhead quiet observer whose hooks compile down to no-ops.
pub(super) struct QuietPassObserver;

impl WalkPassObserver for QuietPassObserver {
    #[inline]
    fn on_visit_enter<Sc, Tr, I, T, MS, TDS>(
        _: &mut WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, MS, TDS>,
        _: Count,
    ) -> (PassStamp, PassClock)
    where
        Sc: ScreenerServicePort,
        Tr: TokenRootsServicePort,
        I: Instruments,
        T: SyntaxTreeServicePort,
    {
        (PassStamp::Unobserved, PassClock::Unobserved)
    }

    #[inline]
    fn on_visit_leave<Sc, Tr, I, T, MS, TDS>(
        _: &mut WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, MS, TDS>,
        _: PassStamp,
        _: PassClock,
    ) where
        Sc: ScreenerServicePort,
        Tr: TokenRootsServicePort,
        I: Instruments,
        T: SyntaxTreeServicePort,
    {
    }

    #[inline]
    fn on_node_loop_start<Sc, Tr, I, T, MS, TDS>(
        _: &WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, MS, TDS>,
    ) -> PassStamp
    where
        Sc: ScreenerServicePort,
        Tr: TokenRootsServicePort,
        I: Instruments,
        T: SyntaxTreeServicePort,
    {
        PassStamp::Unobserved
    }

    #[inline]
    fn on_node_loop_end<Sc, Tr, I, T, MS, TDS>(
        _: &mut WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, MS, TDS>,
        _: PassStamp,
        _: Count,
        _: u64,
    ) where
        Sc: ScreenerServicePort,
        Tr: TokenRootsServicePort,
        I: Instruments,
        T: SyntaxTreeServicePort,
    {
    }

    #[inline]
    fn on_clause_start<Sc, Tr, I, T, MS, TDS>(
        _: &mut WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, MS, TDS>,
        _: Count,
        _: RuleOrdinal,
        _: ClauseId,
    ) -> (usize, PassStamp)
    where
        Sc: ScreenerServicePort,
        Tr: TokenRootsServicePort,
        I: Instruments,
        T: SyntaxTreeServicePort,
    {
        (0, PassStamp::Unobserved)
    }

    #[inline]
    fn on_clause_end<Sc, Tr, I, T, MS, TDS>(
        _: &mut WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, MS, TDS>,
        _: usize,
        _: PassStamp,
        _: Count,
        _: RuleOrdinal,
        _: ClauseId,
    ) -> u64
    where
        Sc: ScreenerServicePort,
        Tr: TokenRootsServicePort,
        I: Instruments,
        T: SyntaxTreeServicePort,
    {
        0
    }

    #[inline]
    fn matcher_timing(_: &mut PassClock) -> MatcherTiming<'_> {
        MatcherTiming::Unobserved
    }

    #[inline]
    fn on_tokens_start<Sc, Tr, I, T, MS, TDS>(
        _: &WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, MS, TDS>,
    ) -> (PassStamp, PassClock)
    where
        Sc: ScreenerServicePort,
        Tr: TokenRootsServicePort,
        I: Instruments,
        T: SyntaxTreeServicePort,
    {
        (PassStamp::Unobserved, PassClock::Unobserved)
    }

    #[inline]
    fn on_tokens_end<Sc, Tr, I, T, MS, TDS>(
        _: &mut WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, MS, TDS>,
        _: PassStamp,
        _: PassClock,
        matcher_clock: PassClock,
    ) -> PassClock
    where
        Sc: ScreenerServicePort,
        Tr: TokenRootsServicePort,
        I: Instruments,
        T: SyntaxTreeServicePort,
    {
        matcher_clock
    }

    #[inline]
    fn on_token_hit_start<Sc, Tr, I, T, MS, TDS>(
        _: &mut WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, MS, TDS>,
        _: Count,
        _: RuleOrdinal,
        _: ClauseId,
    ) -> (usize, PassStamp)
    where
        Sc: ScreenerServicePort,
        Tr: TokenRootsServicePort,
        I: Instruments,
        T: SyntaxTreeServicePort,
    {
        (0, PassStamp::Unobserved)
    }

    #[inline]
    fn on_token_hit_end<Sc, Tr, I, T, MS, TDS>(
        _: &mut WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, MS, TDS>,
        _: usize,
        _: PassStamp,
        _: Count,
        _: RuleOrdinal,
        _: ClauseId,
    ) where
        Sc: ScreenerServicePort,
        Tr: TokenRootsServicePort,
        I: Instruments,
        T: SyntaxTreeServicePort,
    {
    }
}

/// Granular per-kind and per-clause profiling observer.
pub(super) struct ProfiledPassObserver;

impl WalkPassObserver for ProfiledPassObserver {
    #[inline]
    fn on_visit_enter<Sc, Tr, I, T, MS, TDS>(
        reader: &mut WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, MS, TDS>,
        kidx: Count,
    ) -> (PassStamp, PassClock)
    where
        Sc: ScreenerServicePort,
        Tr: TokenRootsServicePort,
        I: Instruments,
        T: SyntaxTreeServicePort,
    {
        let started = reader.owner.stamp(reader.input.profile);
        if let WalkProfile::Profiled(prof) = reader.input.profile {
            prof.nodes_visited.0 += 1;
            bump_idx(&mut prof.per_kind_nodes, kidx, Count(1));
        }
        (started, reader.new_clock())
    }

    #[inline]
    fn on_visit_leave<Sc, Tr, I, T, MS, TDS>(
        reader: &mut WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, MS, TDS>,
        started: PassStamp,
        matcher_clock: PassClock,
    ) where
        Sc: ScreenerServicePort,
        Tr: TokenRootsServicePort,
        I: Instruments,
        T: SyntaxTreeServicePort,
    {
        if let (PassStamp::Recorded(start), WalkProfile::Profiled(prof)) =
            (started, &mut *reader.input.profile)
        {
            prof.walk.visitor_ns += reader.owner.instruments.now_ns().saturating_sub(start.0);
            if let PassClock::Recorded(bd) = matcher_clock {
                merge_breakdown(&mut prof.walk.matcher, bd);
            }
        }
    }

    #[inline]
    fn on_node_loop_start<Sc, Tr, I, T, MS, TDS>(
        reader: &WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, MS, TDS>,
    ) -> PassStamp
    where
        Sc: ScreenerServicePort,
        Tr: TokenRootsServicePort,
        I: Instruments,
        T: SyntaxTreeServicePort,
    {
        reader.owner.stamp(reader.input.profile)
    }

    #[inline]
    fn on_node_loop_end<Sc, Tr, I, T, MS, TDS>(
        reader: &mut WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, MS, TDS>,
        started: PassStamp,
        kidx: Count,
        match_acc_ns: u64,
    ) where
        Sc: ScreenerServicePort,
        Tr: TokenRootsServicePort,
        I: Instruments,
        T: SyntaxTreeServicePort,
    {
        if let (PassStamp::Recorded(start), WalkProfile::Profiled(prof)) =
            (started, &mut *reader.input.profile)
        {
            let tot = reader.owner.instruments.now_ns().saturating_sub(start.0);
            record_gate_ns(prof, kidx, Nanos(tot.saturating_sub(match_acc_ns)));
        }
    }

    #[inline]
    fn on_clause_start<Sc, Tr, I, T, MS, TDS>(
        reader: &mut WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, MS, TDS>,
        kidx: Count,
        rule: RuleOrdinal,
        cid: ClauseId,
    ) -> (usize, PassStamp)
    where
        Sc: ScreenerServicePort,
        Tr: TokenRootsServicePort,
        I: Instruments,
        T: SyntaxTreeServicePort,
    {
        if let WalkProfile::Profiled(prof) = reader.input.profile {
            record_dispatch(prof, kidx, rule, cid);
        }
        (
            reader.hits.len(),
            PassStamp::Recorded(Nanos(reader.owner.instruments.now_ns())),
        )
    }

    #[inline]
    fn on_clause_end<Sc, Tr, I, T, MS, TDS>(
        reader: &mut WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, MS, TDS>,
        before_hits: usize,
        started: PassStamp,
        kidx: Count,
        rule: RuleOrdinal,
        cid: ClauseId,
    ) -> u64
    where
        Sc: ScreenerServicePort,
        Tr: TokenRootsServicePort,
        I: Instruments,
        T: SyntaxTreeServicePort,
    {
        let mut elapsed = 0_u64;
        if let (PassStamp::Recorded(start), WalkProfile::Profiled(prof)) =
            (started, &mut *reader.input.profile)
        {
            let dt = reader.owner.instruments.now_ns().saturating_sub(start.0);
            elapsed = dt;
            record_match_done(prof, Nanos(dt), kidx, rule, cid);
        }
        let added = Count(reader.hits.len().saturating_sub(before_hits));
        if let WalkProfile::Profiled(prof) = reader.input.profile {
            record_hits(prof, rule, cid, added);
        }
        elapsed
    }

    #[inline]
    fn matcher_timing(clock: &mut PassClock) -> MatcherTiming<'_> {
        clock_timing(clock)
    }

    #[inline]
    fn on_tokens_start<Sc, Tr, I, T, MS, TDS>(
        reader: &WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, MS, TDS>,
    ) -> (PassStamp, PassClock)
    where
        Sc: ScreenerServicePort,
        Tr: TokenRootsServicePort,
        I: Instruments,
        T: SyntaxTreeServicePort,
    {
        (reader.owner.stamp(reader.input.profile), reader.new_clock())
    }

    #[inline]
    fn on_tokens_end<Sc, Tr, I, T, MS, TDS>(
        reader: &mut WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, MS, TDS>,
        started: PassStamp,
        tok_clock: PassClock,
        mut matcher_clock: PassClock,
    ) -> PassClock
    where
        Sc: ScreenerServicePort,
        Tr: TokenRootsServicePort,
        I: Instruments,
        T: SyntaxTreeServicePort,
    {
        if let (PassStamp::Recorded(start), WalkProfile::Profiled(prof)) =
            (started, &mut *reader.input.profile)
        {
            prof.walk.token_root_ns += reader.owner.instruments.now_ns().saturating_sub(start.0);
        }
        if let (PassClock::Recorded(dst), PassClock::Recorded(src)) =
            (&mut matcher_clock, tok_clock)
        {
            merge_breakdown(dst, src);
        }
        matcher_clock
    }

    #[inline]
    fn on_token_hit_start<Sc, Tr, I, T, MS, TDS>(
        reader: &mut WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, MS, TDS>,
        kidx: Count,
        rule: RuleOrdinal,
        cid: ClauseId,
    ) -> (usize, PassStamp)
    where
        Sc: ScreenerServicePort,
        Tr: TokenRootsServicePort,
        I: Instruments,
        T: SyntaxTreeServicePort,
    {
        if let WalkProfile::Profiled(prof) = reader.input.profile {
            record_dispatch(prof, kidx, rule, cid);
        }
        (reader.hits.len(), reader.owner.stamp(reader.input.profile))
    }

    #[inline]
    fn on_token_hit_end<Sc, Tr, I, T, MS, TDS>(
        reader: &mut WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, MS, TDS>,
        before_hits: usize,
        started: PassStamp,
        kidx: Count,
        rule: RuleOrdinal,
        cid: ClauseId,
    ) where
        Sc: ScreenerServicePort,
        Tr: TokenRootsServicePort,
        I: Instruments,
        T: SyntaxTreeServicePort,
    {
        if let (PassStamp::Recorded(start), WalkProfile::Profiled(prof)) =
            (started, &mut *reader.input.profile)
        {
            let dt = reader.owner.instruments.now_ns().saturating_sub(start.0);
            record_match_done(prof, Nanos(dt), kidx, rule, cid);
        }
        let added = Count(reader.hits.len().saturating_sub(before_hits));
        if let WalkProfile::Profiled(prof) = reader.input.profile {
            record_hits(prof, rule, cid, added);
        }
    }
}
