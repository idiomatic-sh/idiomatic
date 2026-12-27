//! Static ZST clock adapters eliminating per-opcode timing branches from `dispatch::exec_ops`.

use super::super::super::interface::MatcherServicePort;
use super::super::super::types::{NodeStep, TimeStamp};
use super::super::{MatcherSessionService, checks};
use crate::direct_match::schema::MatcherTiming;
use instrumentation::Instruments as _;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;

/// Static ZST clock adapter eliminating per-opcode timing branches from `exec_ops`.
pub(in super::super) trait LocalOpClock {
    /// Capture a start timestamp before executing a local or axis opcode.
    fn stamp<Owner, T>(
        session_svc: &MatcherSessionService<'_, Owner, T>,
        step: &NodeStep<'_, T::Node>,
    ) -> TimeStamp
    where
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort;

    /// Accumulate elapsed local-predicate nanoseconds after executing a local fact check.
    fn record<Owner, T>(
        session_svc: &MatcherSessionService<'_, Owner, T>,
        started: TimeStamp,
        step: &mut NodeStep<'_, T::Node>,
    ) where
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort;

    /// Accumulate elapsed child-axis nanoseconds.
    fn record_child<Owner, T>(
        session_svc: &MatcherSessionService<'_, Owner, T>,
        started: TimeStamp,
        step: &mut NodeStep<'_, T::Node>,
    ) where
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort;

    /// Accumulate elapsed ancestor-axis nanoseconds.
    fn record_anc<Owner, T>(
        session_svc: &MatcherSessionService<'_, Owner, T>,
        started: TimeStamp,
        step: &mut NodeStep<'_, T::Node>,
    ) where
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort;

    /// Accumulate elapsed descendant-axis nanoseconds.
    fn record_desc<Owner, T>(
        session_svc: &MatcherSessionService<'_, Owner, T>,
        started: TimeStamp,
        step: &mut NodeStep<'_, T::Node>,
    ) where
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort;

    /// Accumulate elapsed unkeyed sibling-axis nanoseconds.
    fn record_sib<Owner, T>(
        session_svc: &MatcherSessionService<'_, Owner, T>,
        started: TimeStamp,
        step: &mut NodeStep<'_, T::Node>,
    ) where
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort;

    /// Accumulate elapsed keyed sibling-axis nanoseconds.
    fn record_keyed_sib<Owner, T>(
        session_svc: &MatcherSessionService<'_, Owner, T>,
        started: TimeStamp,
        step: &mut NodeStep<'_, T::Node>,
    ) where
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort;
}

/// Zero-overhead clock adapter used during quiet (non-profiled) matching.
pub(super) struct QuietLocalClock;

impl LocalOpClock for QuietLocalClock {
    #[inline]
    fn stamp<Owner, T>(
        _: &MatcherSessionService<'_, Owner, T>,
        _: &NodeStep<'_, T::Node>,
    ) -> TimeStamp
    where
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort,
    {
        TimeStamp::Unobserved
    }

    #[inline]
    fn record<Owner, T>(
        _: &MatcherSessionService<'_, Owner, T>,
        _: TimeStamp,
        _: &mut NodeStep<'_, T::Node>,
    ) where
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort,
    {
    }

    #[inline]
    fn record_child<Owner, T>(
        _: &MatcherSessionService<'_, Owner, T>,
        _: TimeStamp,
        _: &mut NodeStep<'_, T::Node>,
    ) where
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort,
    {
    }

    #[inline]
    fn record_anc<Owner, T>(
        _: &MatcherSessionService<'_, Owner, T>,
        _: TimeStamp,
        _: &mut NodeStep<'_, T::Node>,
    ) where
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort,
    {
    }

    #[inline]
    fn record_desc<Owner, T>(
        _: &MatcherSessionService<'_, Owner, T>,
        _: TimeStamp,
        _: &mut NodeStep<'_, T::Node>,
    ) where
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort,
    {
    }

    #[inline]
    fn record_sib<Owner, T>(
        _: &MatcherSessionService<'_, Owner, T>,
        _: TimeStamp,
        _: &mut NodeStep<'_, T::Node>,
    ) where
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort,
    {
    }

    #[inline]
    fn record_keyed_sib<Owner, T>(
        _: &MatcherSessionService<'_, Owner, T>,
        _: TimeStamp,
        _: &mut NodeStep<'_, T::Node>,
    ) where
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort,
    {
    }
}

/// Active nanosecond clock adapter used during profiled matching.
pub(super) struct ProfiledLocalClock;

impl LocalOpClock for ProfiledLocalClock {
    #[inline]
    fn stamp<Owner, T>(
        session_svc: &MatcherSessionService<'_, Owner, T>,
        step: &NodeStep<'_, T::Node>,
    ) -> TimeStamp
    where
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort,
    {
        session_svc.stamp(step)
    }

    #[inline]
    fn record<Owner, T>(
        session_svc: &MatcherSessionService<'_, Owner, T>,
        started: TimeStamp,
        step: &mut NodeStep<'_, T::Node>,
    ) where
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort,
    {
        checks::record_local_ns(session_svc, started, step);
    }

    #[inline]
    fn record_child<Owner, T>(
        session_svc: &MatcherSessionService<'_, Owner, T>,
        started: TimeStamp,
        step: &mut NodeStep<'_, T::Node>,
    ) where
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort,
    {
        if let (TimeStamp::Recorded(start), MatcherTiming::Active(tm)) = (started, &mut step.timing)
        {
            tm.child_ns += session_svc.instruments.now_ns().saturating_sub(start.0);
        }
    }

    #[inline]
    fn record_anc<Owner, T>(
        session_svc: &MatcherSessionService<'_, Owner, T>,
        started: TimeStamp,
        step: &mut NodeStep<'_, T::Node>,
    ) where
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort,
    {
        if let (TimeStamp::Recorded(start), MatcherTiming::Active(tm)) = (started, &mut step.timing)
        {
            tm.anc_ns += session_svc.instruments.now_ns().saturating_sub(start.0);
        }
    }

    #[inline]
    fn record_desc<Owner, T>(
        session_svc: &MatcherSessionService<'_, Owner, T>,
        started: TimeStamp,
        step: &mut NodeStep<'_, T::Node>,
    ) where
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort,
    {
        if let (TimeStamp::Recorded(start), MatcherTiming::Active(tm)) = (started, &mut step.timing)
        {
            tm.desc_ns += session_svc.instruments.now_ns().saturating_sub(start.0);
        }
    }

    #[inline]
    fn record_sib<Owner, T>(
        session_svc: &MatcherSessionService<'_, Owner, T>,
        started: TimeStamp,
        step: &mut NodeStep<'_, T::Node>,
    ) where
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort,
    {
        if let (TimeStamp::Recorded(start), MatcherTiming::Active(tm)) = (started, &mut step.timing)
        {
            tm.sib_ns += session_svc.instruments.now_ns().saturating_sub(start.0);
        }
    }

    #[inline]
    fn record_keyed_sib<Owner, T>(
        session_svc: &MatcherSessionService<'_, Owner, T>,
        started: TimeStamp,
        step: &mut NodeStep<'_, T::Node>,
    ) where
        Owner: MatcherServicePort,
        T: SyntaxTreeServicePort,
    {
        if let (TimeStamp::Recorded(start), MatcherTiming::Active(tm)) = (started, &mut step.timing)
        {
            tm.keyed_sib_ns += session_svc.instruments.now_ns().saturating_sub(start.0);
        }
    }
}
